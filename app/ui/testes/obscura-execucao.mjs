// Roteiro de teste da interface de execução com o Obscura (navegador headless em Rust, via CDP).
// Nunca Chrome headless (AGENTS.md). Roda com o node do Windows:
//
//   node obscura-execucao.mjs <pasta playwright-core> <porta do app> <porta CDP> <pasta de saída> <pasta hello-classico>
//
// Antes: `emulador-mcu abrir --porta <app> --sem-navegador` e `obscura serve -p <cdp> --allow-private-network`.
// O WebSocket do Obscura não entrega mensagens à página (issue #1038 do Obscura); por isso este
// roteiro abre o próprio WebSocket com o app e repassa cada mensagem à página
// (`window.receberMensagem`), mandando o `ack` quando a animação termina — igual ao navegador real.
import { pathToFileURL } from 'node:url';
import fs from 'node:fs';
import path from 'node:path';

const [pwDir, portaApp, portaCdp, saida, pastaHello] = process.argv.slice(2);
const { chromium } = (await import(pathToFileURL(path.join(pwDir, 'index.js')).href)).default;
const BASE = `http://127.0.0.1:${portaApp}`;
// Chave da sessão (EMU-SA-02, docs/14): o app grava num arquivo só do usuário.
const pastaSessao = process.env.EMULADOR_SESSAO_DIR || path.join(process.env.LOCALAPPDATA || process.env.XDG_RUNTIME_DIR || path.join(process.env.HOME || '', '.local', 'share'), 'emulador-mcu');
const chaveDaSessao = (p) => fs.readFileSync(path.join(pastaSessao, `sessao-${p}.chave`), 'utf8').trim();
const CHAVE = chaveDaSessao(portaApp);
fs.mkdirSync(saida, { recursive: true });

const resultados = [];
const ok = (nome, cond, extra = '') => { resultados.push({ nome, ok: !!cond, extra }); console.log(`${cond ? 'OK  ' : 'FALHA'} ${nome} ${extra}`); };
const dormir = (ms) => new Promise((r) => setTimeout(r, ms));

async function agente(acao, args = {}) {
  const r = await fetch(`${BASE}/api/comando`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${CHAVE}` }, body: JSON.stringify({ ator: 'agente', comando: { acao, ...args } }) });
  const j = await r.json();
  if (!j.ok) throw new Error(`${acao}: ${j.erro}`);
  return j.resultado.dados;
}

const browser = await chromium.connectOverCDP(`http://127.0.0.1:${portaCdp}`);
const context = browser.contexts()[0] || await browser.newContext();
const page = await context.newPage();
try { await page.setViewportSize({ width: 1600, height: 1000 }); } catch (e) { console.log('viewport:', e.message); }
const errosConsole = [];
page.on('console', (m) => { if (m.type() === 'error') errosConsole.push(m.text()); });
page.on('pageerror', (e) => errosConsole.push(String(e)));
const cdp = await context.newCDPSession(page);

let n = 0;
async function foto(nome) {
  n++;
  const arq = path.join(saida, `${String(n).padStart(2, '0')}-${nome}`);
  try {
    const r = await cdp.send('Page.captureScreenshot', { format: 'webp', quality: 80 });
    fs.writeFileSync(arq + '.webp', Buffer.from(r.data, 'base64'));
    return arq + '.webp';
  } catch (e) {
    await page.screenshot({ path: arq + '.png' });
    return arq + '.png';
  }
}

for (let tentativa = 1; ; tentativa++) {
  await page.goto(`${BASE}/?chave=${CHAVE}`);
  const pronto = await page.waitForFunction(() => typeof catalogo !== 'undefined' && catalogo && estado, null, { timeout: 15000 }).then(() => true, () => false);
  if (pronto) break;
  if (tentativa >= 3) throw new Error(`a página não carregou: ${errosConsole.join(' || ')}`);
}

// Ponte do WebSocket (o do Obscura não entrega mensagens recebidas).
const ws = new WebSocket(`ws://127.0.0.1:${portaApp}/ws`, { headers: { Authorization: `Bearer ${CHAVE}` } });
let filaPonte = Promise.resolve();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  filaPonte = filaPonte.then(async () => {
    await page.evaluate((x) => window.receberMensagem(x), d).catch(() => {});
    if (d.tipo === 'evento' && d.ator === 'agente') {
      for (let i = 0; i < 400; i++) {
        const ocupado = await page.evaluate(() => processando || fila.length > 0).catch(() => false);
        if (!ocupado) break;
        await dormir(25);
      }
      ws.send(JSON.stringify({ tipo: 'ack', seq: d.seq }));
    }
  });
};
await new Promise((r) => { ws.onopen = r; });
await page.evaluate(() => { document.querySelector('#velocidade').value = '0.5'; });
// O Obscura não tem download: o clique no <a download> com blob: navegaria a página para fora.
// O conteúdo baixado fica em window.__ultimoDownload, que é o que o roteiro confere.
await page.evaluate(() => { HTMLAnchorElement.prototype.click = function () {}; });

// ------------------------------------------------------------ 1. usuário monta LED no GPIO2
await page.click('#lista-paleta button:has-text("ESP32")');
await page.waitForFunction(() => estado.dispositivos.some((d) => d.tipo === 'esp32-devkit-v1'), null, { timeout: 10000 });
const esp = await page.evaluate(() => estado.dispositivos.find((d) => d.tipo === 'esp32-devkit-v1').id);
await page.selectOption('#sel-bancada', esp);
await page.waitForFunction(() => vista.tipo === 'bancada', null, { timeout: 5000 });
for (const nome of ['Resistor', 'LED']) {
  await page.click(`#lista-paleta button:text-is("${nome}")`);
  await page.waitForFunction((t) => estado.pecas.some((p) => p.tipo === t), nome === 'LED' ? 'led' : 'resistor', { timeout: 10000 });
}
const [led, res] = await page.evaluate(() => [estado.pecas.find((p) => p.tipo === 'led').id, estado.pecas.find((p) => p.tipo === 'resistor').id]);
// fios pelo clique pino → pino (evento de clique direto no elemento)
for (const [a, b] of [['placa:GPIO2', `${res}:1`], [`${res}:2`, `${led}:A`], [`${led}:K`, 'placa:GND']]) {
  const antes = await page.evaluate(() => estado.fios.length);
  await page.locator(`[data-ponto="${a}"]`).dispatchEvent('click');
  await page.locator(`[data-ponto="${b}"]`).dispatchEvent('click');
  await page.waitForFunction((k) => estado.fios.length > k, antes, { timeout: 10000 });
}
ok('LED no GPIO2 montado pela interface', await page.evaluate(() => estado.fios.length === 3));
await foto('bancada-esp32-montada');

// ------------------------------------------------------------ 2. carregar firmware pela barra
await page.click('#btn-firmware');
await page.fill('#fw-caminho', pastaHello);
await page.click('#dialogo-ok');
await page.waitForFunction((d) => execs[d] && execs[d].estado === 'pausado', esp, { timeout: 60000 });
ok('firmware carregado (pausado)', true, await page.textContent('#firmware-exec'));
// ------------------------------------------------------------ 3. executar e ver a serial
await page.click('#btn-executar');
await page.waitForFunction(() => document.querySelector('#serial-saida').textContent.includes('Hello world!'), null, { timeout: 300000 });
ok('serial mostra "Hello world!"', true);
ok('LED do GPIO2 apagado (o hello não mexe no pino)', await page.evaluate((id) => !(execs[vista.dispositivo].pecas[id] || {}).aceso, led));
await foto('esp32-hello-serial');

// ------------------------------------------------------------ 4. agente pausa: cursor anima na barra
const pausa = agente('pausar', { dispositivo: esp });
await page.waitForFunction(() => !document.querySelector('#cursor-html').classList.contains('oculto'), null, { timeout: 10000 }).catch(() => {});
await dormir(250);
await foto('agente-clica-pausar');
await pausa;
await page.waitForFunction((d) => execs[d].estado === 'pausado', esp, { timeout: 10000 });
ok('agente pausou e a barra mostra pausado', (await page.textContent('#estado-exec')).startsWith('pausado'));
ok('atividade registra a ação do agente', await page.evaluate(() => document.querySelector('#atividade').textContent.includes('pausado')));

// ------------------------------------------------------------ 5. Arduino Uno: editor + compilar + executar
const uno = (await agente('dispositivo_adicionar', { tipo: 'arduino-uno' })).id;
await agente('vista_mostrar', { vista: 'bancada', dispositivo: uno }).catch(() => {});
await page.selectOption('#sel-bancada', uno);
await page.waitForFunction((d) => vista.dispositivo === d, uno);
const ledU = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'led', x: 470, y: 120, propriedades: { cor: 'verde' } })).id;
const resU = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'resistor', x: 380, y: 120 })).id;
const servo = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'servo', x: 640, y: 690 })).id;
await agente('fio_ligar', { dispositivo: uno, de: 'placa:D13', para: `${resU}:1` });
await agente('fio_ligar', { dispositivo: uno, de: `${resU}:2`, para: `${ledU}:A` });
await agente('fio_ligar', { dispositivo: uno, de: `${ledU}:K`, para: 'placa:GND', cor: 'preto' });
await agente('fio_ligar', { dispositivo: uno, de: 'placa:D9', para: `${servo}:PWM`, cor: 'laranja' });
await agente('fio_ligar', { dispositivo: uno, de: 'placa:5V', para: `${servo}:V+`, cor: 'vermelho' });
await agente('fio_ligar', { dispositivo: uno, de: 'placa:GND2', para: `${servo}:GND`, cor: 'preto' });
const sketch = `// Pisca o D13, move o servo no D9 (pulso por software) e manda números para o plotter.
const int LED = 13;
const int SERVO = 9;
int n = 0;

void pulso(int us) {
  digitalWrite(SERVO, HIGH);
  delayMicroseconds(us);
  digitalWrite(SERVO, LOW);
}

void setup() {
  Serial.begin(9600);
  pinMode(LED, OUTPUT);
  pinMode(SERVO, OUTPUT);
  Serial.println("Ola do Uno!");
}

void loop() {
  int us = 1000 + (n % 11) * 100;
  for (int i = 0; i < 10; i++) {
    pulso(us);
    delay(18);
  }
  digitalWrite(LED, n % 2);
  Serial.print("onda:");
  Serial.print(sin(n * 0.5) * 100);
  Serial.print(" angulo:");
  Serial.println((us - 1000) * 0.18);
  n++;
}
`;
await page.click('.aba-lat[data-aba="codigo"]');
await page.fill('#editor textarea', sketch);
ok('editor recebeu o código', (await page.evaluate(() => editor.valor())).includes('delayMicroseconds'));
await foto('editor-codigo-uno');
await page.click('#btn-compilar');
await page.waitForFunction(() => !document.querySelector('#btn-compilar').disabled, null, { timeout: 600000 });
const compilacao = await page.textContent('#compilacao-saida');
ok('compilou pelo editor (arduino-cli real)', compilacao.startsWith('Compilado para arduino:avr:uno'), compilacao.split('\n').slice(0, 2).join(' | '));
await foto('compilacao-uno');
await page.click('#btn-executar');
await page.waitForFunction(() => document.querySelector('#serial-saida').textContent.includes('angulo:'), null, { timeout: 60000 });
await page.waitForFunction((id) => (execs[vista.dispositivo].pecas[id] || {}).aceso === true, ledU, { timeout: 20000 });
ok('LED do D13 acende pelo estado real do pino', true);
await dormir(1500);
const ang = await page.evaluate((id) => (execs[vista.dispositivo].pecas[id] || {}).angulo, servo);
ok('servo tem ângulo vindo do firmware', typeof ang === 'number', `angulo=${ang}`);
await page.click('.aba-lat[data-aba="atividade"]');
await foto('uno-rodando-led-servo-serial');
await page.click('.aba-inf[data-aba="plotter"]');
await dormir(1200);
ok('plotter tem séries onda e angulo', await page.evaluate(() => plot[vista.dispositivo].series.has('onda') && plot[vista.dispositivo].series.has('angulo')));
await foto('plotter');
await page.click('.aba-inf[data-aba="logica"]');
await page.selectOption('#logica-janela', '5');
await dormir(1500);
ok('aba Lógica desenha D13 e D9', await page.evaluate(() => !!document.querySelector('#logica path[data-pino="D13"]') && !!document.querySelector('#logica path[data-pino="D9"]')));
await foto('logica');
await page.click('#logica-vcd');
const vcd = await page.evaluate(() => window.__ultimoDownload);
ok('exporta VCD', vcd && vcd.nome.endsWith('.vcd') && vcd.texto.includes('$var wire 1'), vcd && vcd.nome);
// serial: envio de texto
await page.click('.aba-inf[data-aba="serial"]');
await page.fill('#serial-entrada', 'oi');
await page.click('#serial-enviar');
const enviou = await page.waitForFunction(() => document.querySelector('#serial-entrada').value === '', null, { timeout: 10000 }).then(() => true, () => false);
ok('envio pela serial aceito', enviou, enviou ? '' : `toast: ${await page.textContent('#toast')} | direto: ${await page.evaluate(async (d) => { try { return JSON.stringify(await pedir({ acao: 'serial_escrever', dispositivo: d, texto: 'x' })); } catch (e) { return 'erro ' + e.message; } }, uno)}`);
// velocidade
await page.selectOption('#vel-exec', '0.1');
await page.waitForFunction((d) => Math.abs(execs[d].velocidade - 0.1) < 1e-6, uno, { timeout: 10000 });
ok('velocidade 0,1× aplicada', true);
await page.click('#btn-pausar');
await page.waitForFunction((d) => execs[d].estado === 'pausado', uno, { timeout: 10000 });
ok('pausar pela barra', true);

// ------------------------------------------------------------ 6. displays (estado injetado) e peças novas
const oled = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'ssd1306', x: 1000, y: 690 })).id;
const lcd = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'lcd1602-i2c', x: 1220, y: 690 })).id;
const pix = (await agente('peca_adicionar', { dispositivo: uno, tipo: 'neopixel', x: 820, y: 690, propriedades: { pixels: 4 } })).id;
for (const t of ['mpu6050', 'sdcard', 'ntc', 'rele']) await agente('peca_adicionar', { dispositivo: uno, tipo: t });
await dormir(500);
// framebuffer 128x64: moldura + faixas, como o SSD1306 devolve (linha a linha, bit mais alto à esquerda)
const bits = new Uint8Array(1024);
const liga = (x, y) => { bits[y * 16 + (x >> 3)] |= 0x80 >> (x & 7); };
for (let x = 0; x < 128; x++) { liga(x, 0); liga(x, 63); }
for (let y = 0; y < 64; y++) { liga(0, y); liga(127, y); }
for (let y = 10; y < 54; y++) for (let x = 10; x < 118; x++) if (((x >> 3) + (y >> 3)) % 2 === 0) liga(x, y);
await page.evaluate(([d, oled, lcd, pix, b64]) => {
  const e = JSON.parse(JSON.stringify(execs[d]));
  e.pecas[oled] = { energizada: true, largura: 128, altura: 64, bits_base64: b64 };
  e.pecas[lcd] = { energizada: true, texto: ['Ola, mundo!', 'emulador-mcu'] };
  e.pecas[pix] = { energizada: true, cores: [[232, 106, 23], [46, 158, 91], [43, 91, 184], [255, 255, 255]] };
  window.receberMensagem({ tipo: 'execucao', dispositivo: d, execucao: e });
}, [uno, oled, lcd, pix, Buffer.from(bits).toString('base64')]);
await dormir(300);
ok('SSD1306 desenha o framebuffer', await page.evaluate((id) => !!document.querySelector(`[data-vivo="${id}"] path.pixels`), oled));
ok('LCD mostra o texto', await page.evaluate((id) => document.querySelector(`[data-vivo="${id}"]`).textContent.includes('Ola,'), lcd));
await foto('displays-pecas-novas');

// ------------------------------------------------------------ 7. Pico com bancada própria
const pico = (await agente('dispositivo_adicionar', { tipo: 'raspberry-pi-pico' })).id;
await page.selectOption('#sel-bancada', pico);
await page.waitForFunction((d) => vista.dispositivo === d, pico);
ok('bancada do Pico com 38 pinos', await page.evaluate(() => document.querySelectorAll('[data-placa="raspberry-pi-pico"] [data-pino]').length) === 38);
await foto('bancada-pico');

// ------------------------------------------------------------ 8. Exportar / Importar
await page.selectOption('#sel-bancada', esp);
await page.click('#btn-exportar');
await page.selectOption('#exp-formato', 'wokwi');
await page.selectOption('#exp-disp', esp);
await page.click('#dialogo-ok');
await page.waitForFunction(() => window.__ultimoDownload && window.__ultimoDownload.nome.endsWith('.json'), null, { timeout: 10000 });
const exportado = await page.evaluate(() => window.__ultimoDownload);
ok('exporta diagram.json do Wokwi', exportado.texto.includes('wokwi-esp32-devkit-v1'), exportado.nome);
const arqImp = path.join(saida, '..', 'importar-teste.json');
fs.writeFileSync(arqImp, exportado.texto);
const nDisp = await page.evaluate(() => estado.dispositivos.length);
await page.click('#btn-importar');
await page.fill('#imp-caminho', arqImp);
await foto('dialogo-importar');
await page.click('#dialogo-ok');
await page.waitForFunction((k) => estado.dispositivos.length > k, nDisp, { timeout: 15000 });
ok('importa de volta como dispositivo novo', true, await page.evaluate(() => vista.dispositivo));
fs.unlinkSync(arqImp);
await foto('importado');

ok('código do editor guardado no laboratório', await page.evaluate(() => estado.dispositivos.some((d) => typeof d.codigo === 'string' && d.codigo.includes('setup'))));

// ------------------------------------------------------------ aula e gravação (integração 3)
const roteiroAula = path.resolve(path.join(path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..', '..', '..', 'exemplos', 'aulas', 'pisca-led-gpio2', 'roteiro.json'));
await page.click('.aba-lat[data-aba="aula"]');
await page.click('#aula-abrir');
await page.fill('#aula-caminho', roteiroAula);
await page.click('#dialogo-ok');
await page.waitForFunction(() => document.querySelectorAll('#lat-aula ul.checagens li').length >= 4, null, { timeout: 10000 }).catch(() => {});
ok('aula aberta mostra as checagens', await page.evaluate(() => document.querySelectorAll('#lat-aula ul.checagens li').length >= 4), roteiroAula);
await page.click('#aula-corrigir');
await page.waitForFunction(() => document.querySelector('#lat-aula .nota'), null, { timeout: 60000 }).catch(() => {});
const nota = await page.evaluate(() => (document.querySelector('#lat-aula .nota') || {}).textContent || '');
ok('corrigir mostra a nota', /Nota \d+ de 100/.test(nota), nota);
await foto('aula-corrigida');
await page.click('#aula-fechar');
const dispGrav = await page.evaluate(() => (estado.dispositivos.find((d) => catalogo.placas.some((p) => p.dispositivo === d.tipo)) || {}).id);
if (dispGrav) {
  await page.evaluate((d) => { vista = { tipo: 'bancada', dispositivo: d }; renderizar(); }, dispGrav);
  await dormir(300);
}
await page.click('#btn-gravar');
await dormir(300);
ok('gravar liga a gravação', await page.evaluate(() => document.querySelector('#btn-gravar').classList.contains('gravando')));
await agente('peca_adicionar', { dispositivo: dispGrav, tipo: 'display-7seg' });
await page.click('#btn-gravar');
await dormir(1500);
ok('parar salva a sessão', await page.evaluate(() => !document.querySelector('#btn-gravar').classList.contains('gravando')));
ok('peça nova (7 segmentos) desenhada', await page.evaluate(() => estado.pecas.some((p) => p.tipo === 'display-7seg')));
await foto('peca-7seg');
const svgExp = await page.evaluate(async (d) => { await window.exportarBancada('svg', d); return window.__ultimoDownload; }, dispGrav).catch((e) => ({ nome: '', texto: String(e) }));
ok('exporta SVG da bancada', svgExp.nome.endsWith('.svg') && svgExp.texto.includes('<svg') && svgExp.texto.includes('<style'), `${svgExp.texto.length} caracteres`);
const bom = await page.evaluate(async (d) => { await window.exportarBancada('materiais', d); return window.__ultimoDownload; }, dispGrav).catch((e) => ({ nome: '', texto: String(e) }));
ok('lista de materiais tem a placa e o 7 segmentos', bom.nome.endsWith('.csv') && /7 segmentos/i.test(bom.texto) && /ESP32 DevKit/.test(bom.texto), bom.texto.replace(/\s+/g, ' ').slice(0, 160));
const zipProj = await page.evaluate(async (d) => {
  await window.exportarBancada('projeto', d);
  const u = window.__ultimoDownload;
  return { nome: u.nome, pk: u.texto[0] === 0x50 && u.texto[1] === 0x4b, tam: u.texto.length };
}, dispGrav).catch((e) => ({ nome: String(e), pk: false, tam: 0 }));
ok('exporta o projeto inteiro em .zip', zipProj.nome.endsWith('.zip') && zipProj.pk && zipProj.tam > 200, `${zipProj.nome} ${zipProj.tam} bytes`);
const pngExp = await page.evaluate(async (d) => { await window.exportarBancada('png', d); return window.__ultimoDownload; }, dispGrav).catch((e) => ({ nome: '', texto: String(e) }));
// O Obscura não rasteriza SVG em <img>/canvas: o PNG só é conferido num navegador com desenho.
if (pngExp.nome.endsWith('.png')) ok('exporta PNG da bancada', true, pngExp.texto);
else console.log(`PULADO exporta PNG da bancada (o Obscura não desenha SVG em canvas): ${String(pngExp.texto).split('\n')[0]}`);

// ------------------------------------------------------------ Mega: exemplo do editor e Serial1 (UART1)
const mega = (await agente('dispositivo_adicionar', { tipo: 'arduino-mega' })).id;
await page.selectOption('#sel-bancada', mega);
await page.waitForFunction((d) => vista.dispositivo === d, mega);
await page.click('.aba-lat[data-aba="codigo"]');
await dormir(300);
ok('editor do Mega traz o exemplo com Serial1', (await page.evaluate(() => editor.valor())).includes('Serial1'));
await page.click('#btn-compilar');
await page.waitForFunction(() => !document.querySelector('#btn-compilar').disabled, null, { timeout: 600000 });
const compMega = await page.textContent('#compilacao-saida');
ok('compilou o exemplo do Mega', compMega.startsWith('Compilado para arduino:avr:mega'), compMega.split('\n')[0]);
await page.waitForFunction((d) => execs[d], mega, { timeout: 20000 }).catch(() => {});
await page.click('#btn-executar');
await page.click('.aba-inf[data-aba="serial"]');
ok('seletor de porta tem 4 UARTs no Mega', (await page.$$eval('#serial-porta option', (o) => o.length)) === 4);
await page.selectOption('#serial-porta', '1');
await page.waitForFunction(() => /\d+/.test(document.querySelector('#serial-saida').textContent), null, { timeout: 30000 }).catch(() => {});
const uart1 = await page.textContent('#serial-saida');
ok('UART1 do Mega mostra o analogRead(A15)', /^\d+$/m.test(uart1), JSON.stringify(uart1.slice(0, 40)));
await foto('mega-uart1');
await page.selectOption('#serial-porta', '0');
await page.click('#btn-pausar').catch(() => {});

// ------------------------------------------------------------ captura da rede (.pcap)
// Roteador + PC virtual: o DHCP do PC entra na captura ligada pelo botão do painel de eventos.
await page.click('#btn-mapa');
const rot = (await agente('dispositivo_adicionar', { tipo: 'roteador-wifi' })).id;
const pcv = (await agente('dispositivo_adicionar', { tipo: 'pc-virtual' })).id;
await page.click('#sim-captura');
await page.waitForFunction(() => /Parar/.test(document.querySelector('#sim-captura').textContent), null, { timeout: 5000 }).catch(() => {});
ok('botão Capturar liga a captura', /Parar/.test(await page.textContent('#sim-captura')));
await agente('rede_conectar', { a: pcv, b: rot }).catch((e) => console.log('rede_conectar:', String(e)));
await page.waitForFunction(async () => {
  const r = await fetch('/api/comando', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ator: 'usuario', comando: { acao: 'rede_captura' } }) });
  const j = await r.json();
  return j.ok && j.resultado.dados.quadros >= 4;
}, null, { timeout: 20000, polling: 500 }).catch(() => {});
await page.click('#sim-pcap');
await dormir(500);
const pcap = await page.evaluate(() => { const u = window.__ultimoDownload; return u ? { nome: u.nome, magic: Array.from(u.texto.slice(0, 4)), tam: u.texto.length } : null; });
ok('Baixar .pcap traz o DHCP do PC virtual', !!pcap && pcap.nome === 'rede.pcap' && pcap.magic.join(',') === '212,195,178,161' && pcap.tam > 24 + 4 * 300, JSON.stringify(pcap));
await page.click('#sim-captura');
await foto('captura-pcap');

// Painel de rede do dispositivo selecionado: falha no PC virtual e Wi-Fi no roteador.
await page.evaluate((id) => { selecionado = { tipo: 'dispositivo', id }; renderizarSelecao(); }, pcv);
await page.waitForSelector('#rede-perda_pct', { timeout: 5000 }).catch(() => {});
await page.fill('#rede-perda_pct', '25');
await page.dispatchEvent('#rede-perda_pct', 'change');
await dormir(600);
const falhaLab = (await agente('laboratorio_estado', {})).dispositivos.find((d) => d.id === pcv).rede.falha;
ok('painel de rede grava a falha do PC virtual', !!falhaLab && falhaLab.perda_pct === 25, JSON.stringify(falhaLab));
await page.evaluate((id) => { selecionado = { tipo: 'dispositivo', id }; renderizarSelecao(); }, rot);
await page.waitForSelector('#rede-ssid', { timeout: 5000 }).catch(() => {});
await page.fill('#rede-ssid', 'aula-wifi');
await page.dispatchEvent('#rede-ssid', 'change');
await dormir(600);
const wifiLab = (await agente('laboratorio_estado', {})).dispositivos.find((d) => d.id === rot).rede.wifi;
ok('painel do roteador grava o SSID', !!wifiLab && wifiLab.ssid === 'aula-wifi', JSON.stringify(wifiLab));
await foto('painel-rede');

// ------------------------------------------------------------ fim
await page.click('#btn-mapa');
await dormir(400);
await foto('mapa-final');
const temaAntes = await page.evaluate(() => document.documentElement.getAttribute('data-tema'));
await page.click('#btn-tema');
await dormir(300);
const temaDepois = await page.evaluate(() => document.documentElement.getAttribute('data-tema'));
ok('botão troca o tema', temaAntes !== temaDepois, `${temaAntes} → ${temaDepois}`);
await foto(`mapa-tema-${temaDepois}`);
await page.click('#btn-tema');
ok('sem erros no console', errosConsole.length === 0, errosConsole.slice(0, 5).join(' || '));
const recursos = await page.evaluate(() => performance.getEntriesByType('resource').map((r) => r.name).filter((u) => !u.startsWith(location.origin) && !u.startsWith('blob:') && !u.startsWith('data:')));
ok('sem recurso externo', recursos.length === 0, recursos.join(' '));
fs.writeFileSync(path.join(saida, 'resultado.json'), JSON.stringify({ resultados, errosConsole }, null, 2));
ws.close();
await page.close();
await browser.close().catch(() => {});
const falhas = resultados.filter((r) => !r.ok).length;
console.log(`\n${resultados.length - falhas}/${resultados.length} verificações ok`);
process.exit(falhas ? 1 : 0);
