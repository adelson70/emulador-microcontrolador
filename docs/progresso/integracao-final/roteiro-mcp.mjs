// Roteiro MCP de exemplo (integração final): o próprio `emulador-mcu mcp` sobe o app na porta dada;
// o Obscura (CDP) acompanha a página e confere montar → firmware → executar → serial.
// Nunca Chrome headless (AGENTS.md). Roda com o node do Windows:
//
//   obscura.exe serve -p 9950 --allow-private-network      (guardar o PID e encerrar só ele)
//   node roteiro-mcp.mjs <emulador-mcu.exe> <pasta playwright-core> 4950 9950 <saída> <mcus/esp32/testes/hello-classico>
//
// O processo `mcp` é filho deste script e é encerrado pelo PID no fim. Resultado em <saída>/resultado.json.
import { spawn } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import fs from 'node:fs';
import path from 'node:path';

const [exe, pwDir, porta, portaCdp, saida, pastaHello] = process.argv.slice(2);
const { chromium } = (await import(pathToFileURL(path.join(pwDir, 'index.js')).href)).default;
fs.mkdirSync(saida, { recursive: true });
const dormir = (ms) => new Promise((r) => setTimeout(r, ms));
// Chave da sessão (EMU-SA-02, docs/14): o app grava num arquivo só do usuário.
const pastaSessao = process.env.EMULADOR_SESSAO_DIR || path.join(process.env.LOCALAPPDATA || process.env.XDG_RUNTIME_DIR || path.join(process.env.HOME || '', '.local', 'share'), 'emulador-mcu');
const chaveDaSessao = (p) => fs.readFileSync(path.join(pastaSessao, `sessao-${p}.chave`), 'utf8').trim();
const resultados = [];
const ok = (nome, cond, extra = '') => { resultados.push({ nome, ok: !!cond, extra }); console.log(`${cond ? 'OK   ' : 'FALHA'} ${nome} ${extra}`); };

const mcp = spawn(exe, ['mcp', '--porta', porta, '--sem-navegador'], { stdio: ['pipe', 'pipe', 'pipe'] });
console.log('PID mcp', mcp.pid);
mcp.stderr.on('data', (d) => process.stderr.write('[mcp] ' + d));
let buf = ''; const pendentes = new Map(); let seq = 0;
mcp.stdout.on('data', (d) => {
  buf += d; let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const linha = buf.slice(0, i).trim(); buf = buf.slice(i + 1);
    if (!linha) continue;
    const j = JSON.parse(linha);
    if (j.id != null && pendentes.has(j.id)) { pendentes.get(j.id)(j); pendentes.delete(j.id); }
  }
});
function rpc(method, params) {
  const id = ++seq;
  mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
  return new Promise((r) => pendentes.set(id, r));
}
const chamadas = [];
async function ferramenta(name, args = {}) {
  const t0 = Date.now();
  const r = await rpc('tools/call', { name, arguments: args });
  const texto = r.result?.content?.[0]?.text ?? JSON.stringify(r.error);
  const erro = !!(r.error || r.result?.isError);
  chamadas.push({ name, args, erro, ms: Date.now() - t0, texto: texto.slice(0, 300) });
  if (erro) throw new Error(`${name}: ${texto}`);
  const k = texto.indexOf('\n');
  let dados = null; if (k >= 0) { try { dados = JSON.parse(texto.slice(k + 1)); } catch {} }
  return { texto, dados };
}

let browser;
try {
  const init = await rpc('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'roteiro', version: '1' } });
  ok('initialize', init.result?.protocolVersion, init.result?.protocolVersion);
  mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }) + '\n');
  const lista = await rpc('tools/list', {});
  ok('tools/list com 42 ferramentas', lista.result.tools.length === 42, `(${lista.result.tools.length})`);

  // Obscura acompanha a página do app
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${portaCdp}`);
  const context = browser.contexts()[0] || await browser.newContext();
  const page = await context.newPage();
  try { await page.setViewportSize({ width: 1600, height: 1000 }); } catch {}
  const errosConsole = [];
  page.on('console', (m) => { if (m.type() === 'error') errosConsole.push(m.text()); });
  page.on('pageerror', (e) => errosConsole.push(String(e)));
  const cdp = await context.newCDPSession(page);
  let n = 0;
  const foto = async (nome) => { n++; const r = await cdp.send('Page.captureScreenshot', { format: 'png' }); const a = path.join(saida, `${String(n).padStart(2, '0')}-${nome}.png`); fs.writeFileSync(a, Buffer.from(r.data, 'base64')); };
  const CHAVE = chaveDaSessao(porta);
  for (let t = 1; ; t++) {
    await page.goto(`http://127.0.0.1:${porta}/?chave=${CHAVE}`);
    if (await page.waitForFunction(() => typeof catalogo !== 'undefined' && catalogo && estado, null, { timeout: 15000 }).then(() => true, () => false)) break;
    if (t >= 3) throw new Error('página não carregou: ' + errosConsole.join(' | '));
  }
  // Ponte do WebSocket (o WS do Obscura não entrega mensagens; issue #1038)
  const ws = new WebSocket(`ws://127.0.0.1:${porta}/ws`, { headers: { Authorization: `Bearer ${CHAVE}` } });
  let filaPonte = Promise.resolve();
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    filaPonte = filaPonte.then(async () => {
      await page.evaluate((x) => window.receberMensagem(x), d).catch(() => {});
      if (d.tipo === 'evento' && d.ator === 'agente') {
        for (let i = 0; i < 400; i++) { if (!(await page.evaluate(() => processando || fila.length > 0).catch(() => false))) break; await dormir(25); }
        ws.send(JSON.stringify({ tipo: 'ack', seq: d.seq }));
      }
    });
  };
  await new Promise((r) => { ws.onopen = r; });

  // 1. montar
  const esp = (await ferramenta('dispositivo_adicionar', { tipo: 'esp32-devkit-v1', nome: 'esp-roteiro' })).dados.id;
  ok('dispositivo_adicionar', esp, esp);
  const res = (await ferramenta('peca_adicionar', { dispositivo: esp, tipo: 'resistor', x: 420, y: 200 })).dados.id;
  const led = (await ferramenta('peca_adicionar', { dispositivo: esp, tipo: 'led', x: 520, y: 200 })).dados.id;
  ok('peca_adicionar resistor + led', res && led, `${res} ${led}`);
  await ferramenta('fio_ligar', { dispositivo: esp, de: 'placa:GPIO2', para: `${res}:1` });
  await ferramenta('fio_ligar', { dispositivo: esp, de: `${res}:2`, para: `${led}:A` });
  await ferramenta('fio_ligar', { dispositivo: esp, de: `${led}:K`, para: 'placa:GND' });
  const est = (await ferramenta('laboratorio_estado')).dados;
  ok('3 fios no estado', (est.fios || []).length === 3, `(${(est.fios || []).length})`);
  const av = await ferramenta('circuito_verificar', { dispositivo: esp });
  ok('circuito_verificar respondeu', true, av.texto.split('\n')[0]);
  await page.waitForFunction((k) => estado.fios.length === k, 3, { timeout: 10000 }).catch(() => {});
  ok('página (Obscura) mostra os 3 fios', await page.evaluate(() => estado.fios.length) === 3);
  await foto('montado');

  // 2. carregar firmware
  const fw = await ferramenta('firmware_carregar', { dispositivo: esp, caminho: pastaHello });
  ok('firmware_carregar', true, fw.texto.split('\n')[0]);
  // 3. executar
  await ferramenta('executar', { dispositivo: esp });
  // 4. serial
  const se = await ferramenta('serial_esperar', { dispositivo: esp, texto: 'Hello world!', timeout: 120 });
  ok('serial_esperar "Hello world!" (MCP)', se.texto.includes('Hello world!'));
  const vis = await page.waitForFunction(() => (document.querySelector('#serial-saida')?.textContent || '').includes('Hello world!'), null, { timeout: 60000 }).then(() => true, () => false);
  ok('Obscura: painel Serial mostra "Hello world!"', vis);
  const ee = await ferramenta('execucao_estado', { dispositivo: esp });
  ok('execucao_estado', true, ee.texto.split('\n')[0]);
  await foto('serial-hello');
  await ferramenta('pausar', { dispositivo: esp });
  ok('pausar', true);
  ok('sem erro no console da página', errosConsole.length === 0, errosConsole.slice(0, 3).join(' | '));
  ws.close();
} catch (e) {
  ok('roteiro sem exceção', false, String(e.message || e));
} finally {
  fs.writeFileSync(path.join(saida, 'resultado.json'), JSON.stringify({ resultados, chamadas }, null, 2));
  try { await browser?.close(); } catch {}
  mcp.stdin.end();
  await dormir(500);
  try { process.kill(mcp.pid); } catch {}
  const falhas = resultados.filter((r) => !r.ok).length;
  console.log(`\n${resultados.length - falhas}/${resultados.length} ok; ${chamadas.length} chamadas MCP`);
  process.exit(falhas ? 1 : 0);
}
