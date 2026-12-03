// Tira as telas do site (site/img) com o Obscura, a partir do app rodando de verdade.
// Nunca Chrome headless (AGENTS.md). Roda com o node do Windows:
//
//   node telas-site.mjs <pasta playwright-core> <porta app> <porta CDP> <pasta de saída> <raiz do repo> <pasta temp>
//
// Antes: `emulador-mcu abrir --porta <app> --sem-navegador` e `obscura serve -p <cdp> --allow-private-network`.
// O WebSocket do Obscura não entrega mensagens à página (issue #1038 do Obscura): como em
// app/ui/testes/obscura-execucao.mjs, este roteiro repassa as mensagens e manda o ack.
import { pathToFileURL } from 'node:url';
import fs from 'node:fs';
import path from 'node:path';

const [pwDir, portaApp, portaCdp, saida, raiz, temp] = process.argv.slice(2);
const { chromium } = (await import(pathToFileURL(path.join(pwDir, 'index.js')).href)).default;
const BASE = `http://127.0.0.1:${portaApp}`;
// Chave da sessão (EMU-SA-02, docs/14): o app grava num arquivo só do usuário.
const pastaSessao = process.env.EMULADOR_SESSAO_DIR || path.join(process.env.LOCALAPPDATA || process.env.XDG_RUNTIME_DIR || path.join(process.env.HOME || '', '.local', 'share'), 'emulador-mcu');
const chaveDaSessao = (p) => fs.readFileSync(path.join(pastaSessao, `sessao-${p}.chave`), 'utf8').trim();
const CHAVE = chaveDaSessao(portaApp);
fs.mkdirSync(saida, { recursive: true });
const dormir = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log(...a);

async function agente(acao, args = {}) {
  const r = await fetch(`${BASE}/api/comando`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${CHAVE}` }, body: JSON.stringify({ ator: 'agente', comando: { acao, ...args } }) });
  const j = await r.json();
  if (!j.ok) throw new Error(`${acao}: ${j.erro}`);
  return j.resultado.dados;
}

async function usuario(acao, args = {}) {
  const r = await fetch(`${BASE}/api/comando`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${CHAVE}` }, body: JSON.stringify({ ator: 'usuario', comando: { acao, ...args } }) });
  const j = await r.json();
  if (!j.ok) throw new Error(`${acao}: ${j.erro}`);
  return j.resultado.dados;
}

const browser = await chromium.connectOverCDP(`http://127.0.0.1:${portaCdp}`);
const context = browser.contexts()[0] || await browser.newContext();
const page = await context.newPage();
await page.setViewportSize({ width: 1600, height: 1000 }).catch((e) => log('viewport:', e.message));
const erros = [];
page.on('console', (m) => { if (m.type() === 'error') erros.push(m.text()); });
page.on('pageerror', (e) => erros.push(String(e)));
const cdp = await context.newCDPSession(page);
async function foto(nome) {
  const r = await cdp.send('Page.captureScreenshot', { format: 'png' });
  const arq = path.join(saida, nome + '.png');
  fs.writeFileSync(arq, Buffer.from(r.data, 'base64'));
  log('foto', arq);
}

for (let t = 1; ; t++) {
  await page.goto(`${BASE}/?chave=${CHAVE}`);
  if (await page.waitForFunction(() => typeof catalogo !== 'undefined' && catalogo && estado, null, { timeout: 15000 }).then(() => true, () => false)) break;
  if (t >= 3) throw new Error('a página não carregou: ' + erros.join(' | '));
}
const ws = new WebSocket(`ws://127.0.0.1:${portaApp}/ws`, { headers: { Authorization: `Bearer ${CHAVE}` } });
let fila = Promise.resolve();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  fila = fila.then(async () => {
    await page.evaluate((x) => window.receberMensagem(x), d).catch(() => {});
    if (d.tipo === 'evento' && d.ator === 'agente') {
      for (let i = 0; i < 400; i++) {
        if (!(await page.evaluate(() => processando || fila.length > 0).catch(() => false))) break;
        await dormir(25);
      }
      ws.send(JSON.stringify({ tipo: 'ack', seq: d.seq }));
    }
  });
};
await new Promise((r) => { ws.onopen = r; });
await page.evaluate(() => { document.querySelector('#velocidade').value = '0.5'; });

// ------------------------------------------------------------ 1. ESP32: boot real e serial
await agente('laboratorio_novo', { nome: 'ESP32: hello' });
const esp = (await agente('dispositivo_adicionar', { tipo: 'esp32-devkit-v1' })).id;
await agente('vista_mostrar', { vista: 'bancada', dispositivo: esp });
const r2 = (await agente('peca_adicionar', { dispositivo: esp, tipo: 'resistor', x: 420, y: 140 })).id;
const l2 = (await agente('peca_adicionar', { dispositivo: esp, tipo: 'led', x: 510, y: 140, propriedades: { cor: 'vermelho' } })).id;
await agente('fio_ligar', { dispositivo: esp, de: 'placa:GPIO2', para: `${r2}:1` });
await agente('fio_ligar', { dispositivo: esp, de: `${r2}:2`, para: `${l2}:A` });
await agente('fio_ligar', { dispositivo: esp, de: `${l2}:K`, para: 'placa:GND', cor: 'preto' });
await agente('firmware_carregar', { dispositivo: esp, caminho: path.join(raiz, 'mcus', 'esp32', 'testes', 'hello-classico') });
await agente('executar', { dispositivo: esp, velocidade: 0 });
await agente('serial_esperar', { dispositivo: esp, texto: 'Hello world!', timeout: 120 });
await page.click('.aba-inf[data-aba="serial"]').catch(() => {});
await page.click('.aba-lat[data-aba="atividade"]').catch(() => {});
await dormir(1500);
await foto('esp32-serial');
await agente('pausar', { dispositivo: esp });

// ------------------------------------------------------------ 2. Rede: ESP32 real + DHCP passo a passo
// Mesmo laboratório de exemplos/rede-wifi-apsta, montado pelo agente (abrir o arquivo mostraria
// o caminho do disco na Atividade).
await agente('laboratorio_novo', { nome: 'Rede: ESP32 + PC virtual + servidor HTTP' });
await agente('vista_mostrar', { vista: 'mapa' });
const rot = (await agente('dispositivo_adicionar', { tipo: 'roteador-wifi', nome: 'Roteador', x: 700, y: 200 })).id;
const e1 = (await agente('dispositivo_adicionar', { tipo: 'esp32-devkit-v1', nome: 'esp32-apsta', x: 350, y: 450 })).id;
const pc = (await agente('dispositivo_adicionar', { tipo: 'pc-virtual', nome: 'PC', x: 700, y: 560 })).id;
const srv = (await agente('dispositivo_adicionar', { tipo: 'servidor-http', nome: 'Servidor', x: 1050, y: 450 })).id;
const net = (await agente('dispositivo_adicionar', { tipo: 'nuvem-internet', nome: 'Internet', x: 1100, y: 150 })).id;
await agente('rede_conectar', { a: e1, b: rot, meio: 'wifi' });
await agente('rede_conectar', { a: pc, b: rot, meio: 'wifi' });
await agente('rede_conectar', { a: srv, b: rot, meio: 'cabo' });
await agente('rede_conectar', { a: rot, b: net, meio: 'cabo' });
await agente('rede_wifi', { roteador: rot, ssid: 'esp32sim', senha: 'esp32sim-pass' });
await agente('firmware_carregar', { dispositivo: e1, caminho: path.join(raiz, 'execucao', 'testes', 'wifi-apsta-classico') });
await agente('vista_mostrar', { vista: 'mapa' });
await page.click('.aba-lat[data-aba="atividade"]').catch(() => {});
await agente('simulacao', { ligar: true, protocolos: ['dhcp'] });
for (let i = 0; i < 8; i++) {
  const r = await agente('simulacao', { passos: 1, ate_ms: 20000 });
  const ult = (r.entregues || []).slice(-1)[0];
  log('passo', i + 1, ult ? `${ult.de || ult.origem}: ${ult.resumo}` : JSON.stringify(r).slice(0, 120));
  await dormir(600);
  if (ult && /ACK/i.test(ult.resumo || '')) break;
}
await foto('simulacao-dhcp');
await agente('simulacao', { ligar: false });
await agente('executar', { dispositivo: e1, velocidade: 0 });
const ping = await agente('serial_esperar', { dispositivo: e1, texto: 'PING done', timeout: 120 }).then(() => true, (e) => { log('ping:', e.message); return false; });
log('PING done na serial:', ping);
const ev = await agente('eventos', { protocolos: ['icmp'], limite: 5 });
log('eventos icmp:', ev.total);
await agente('pausar', { dispositivo: e1 }).catch(() => {});
await agente('vista_mostrar', { vista: 'mapa' });
await page.click('#sim-filtro input[data-p="dhcp"]').catch((e) => log('filtro dhcp:', e.message));
await page.click('#sim-filtro input[data-p="icmp"]').catch((e) => log('filtro icmp:', e.message));
await dormir(1200);
await foto('mapa-ping');

// ------------------------------------------------------------ 3. Arduino Uno: LED + servo, compilado e rodando
await agente('laboratorio_novo', { nome: 'Uno: pisca e servo' });
const uno = (await agente('dispositivo_adicionar', { tipo: 'arduino-uno', nome: 'uno' })).id;
await agente('vista_mostrar', { vista: 'bancada', dispositivo: uno });
await page.waitForFunction((d) => vista.dispositivo === d, uno, { timeout: 10000 });
const res = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'resistor', x: 380, y: 120 })).id;
const led = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'led', x: 470, y: 120, propriedades: { cor: 'verde' } })).id;
const servo = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'servo', x: 640, y: 690 })).id;
await agente('fio_ligar', { dispositivo: uno, de: 'placa:D13', para: `${res}:1` });
await agente('fio_ligar', { dispositivo: uno, de: `${res}:2`, para: `${led}:A` });
await agente('fio_ligar', { dispositivo: uno, de: `${led}:K`, para: 'placa:GND', cor: 'preto' });
await agente('fio_ligar', { dispositivo: uno, de: 'placa:D9', para: `${servo}:PWM`, cor: 'laranja' });
await agente('fio_ligar', { dispositivo: uno, de: 'placa:5V', para: `${servo}:V+`, cor: 'vermelho' });
await agente('fio_ligar', { dispositivo: uno, de: 'placa:GND2', para: `${servo}:GND`, cor: 'preto' });
const sketch = fs.readFileSync(path.join(raiz, 'exemplos', 'uno-pisca-servo', 'uno-pisca-servo.ino'), 'utf8');
await page.click('.aba-lat[data-aba="codigo"]');
await page.fill('#editor textarea', sketch);
const comp = await agente('compilar', { codigo: sketch, dispositivo: uno, fqbn: 'arduino:avr:uno' });
log('compilado:', comp.sucesso, JSON.stringify(comp.uso || {}));
await agente('executar', { dispositivo: uno, velocidade: 1 });
await agente('serial_esperar', { dispositivo: uno, texto: 'angulo', timeout: 30 });
await page.waitForFunction((id) => (execs[vista.dispositivo].pecas[id] || {}).aceso === true, led, { timeout: 20000 });
await page.click('.aba-inf[data-aba="serial"]').catch(() => {});
await page.click('.aba-lat[data-aba="codigo"]').catch(() => {});
await page.evaluate(() => { document.querySelector('#velocidade').value = '1'; document.querySelector('#velocidade').dispatchEvent(new Event('change')); }).catch(() => {});
// Tela principal: o agente clica em Executar com o LED do D13 aceso (pausado no meio do pisca).
const aceso = () => page.evaluate((id) => !!(execs[vista.dispositivo].pecas[id] || {}).aceso, led);
for (let t = 1; t <= 6; t++) {
  await page.waitForFunction((id) => (execs[vista.dispositivo].pecas[id] || {}).aceso === true, led, { timeout: 20000 });
  await usuario('pausar', { dispositivo: uno });
  await dormir(300);
  if (await aceso()) break;
  await usuario('executar', { dispositivo: uno, velocidade: 1 });
}
const exec = agente('executar', { dispositivo: uno, velocidade: 1 });
await page.waitForFunction(() => !document.querySelector('#cursor-html').classList.contains('oculto'), null, { timeout: 10000 }).catch(() => {});
await dormir(600);
log('LED aceso na tela principal:', await aceso());
await foto('bancada-uno');
await exec;
await page.click('.aba-inf[data-aba="logica"]');
await page.selectOption('#logica-janela', '5').catch(() => {});
await dormir(2500);
await foto('logica-uno');
await agente('pausar', { dispositivo: uno });
await agente('dizer', { texto: 'Pronto.' });
// guarda o laboratório do exemplo (sem caminho de temp no nome)
await agente('laboratorio_salvar', { caminho: path.join(temp, 'uno-pisca-servo-laboratorio.json') });

const recursos = await page.evaluate(() => performance.getEntriesByType('resource').map((r) => r.name).filter((u) => !u.startsWith(location.origin) && !u.startsWith('blob:') && !u.startsWith('data:')));
log('erros no console:', JSON.stringify(erros));
log('recursos externos:', JSON.stringify(recursos));
ws.close();
await page.close();
await browser.close().catch(() => {});
process.exit(0);
