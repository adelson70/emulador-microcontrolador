'use strict';
// Interface do laboratório: Mapa (dispositivos e rede) e Bancada (placa + protoboard + peças).
// Recebe o estado e os eventos ao vivo pelo WebSocket. Eventos do agente (MCP) são animados com o
// cursor do agente antes de aparecerem; ao terminar, a interface manda "ack" e o servidor libera
// a resposta da ferramenta. Ver docs/14. A execução do firmware (barra, serial, plotter, lógica,
// peças vivas) fica em execucao.js; o editor de código em editor.js.

const NS = 'http://www.w3.org/2000/svg';
const $ = (s) => document.querySelector(s);
const tela = $('#tela');
const conteudo = $('#camada-conteudo');
const cursor = $('#camada-cursor');

let estado = null;
let catalogo = null;
let vista = { tipo: 'mapa', dispositivo: null };
let selecionado = null; // { tipo: 'peca'|'fio'|'dispositivo'|'link', id }
let fioPendente = null; // ponto inicial de um fio sendo criado pelo usuário
let linkPendente = null; // dispositivo inicial de um link (Shift+clique)
let ws = null;
let recebeuWs = false;
const fila = [];
let processando = false;
let posCursor = { x: 700, y: 400 };

// ---------------------------------------------------------------- geometria
// Pinos do ESP32 DevKit V1, usados enquanto o catálogo não chegou.
const ESQ = ['EN', 'GPIO36', 'GPIO39', 'GPIO34', 'GPIO35', 'GPIO32', 'GPIO33', 'GPIO25', 'GPIO26', 'GPIO27', 'GPIO14', 'GPIO12', 'GPIO13', 'GND', 'VIN'];
const DIR = ['GPIO23', 'GPIO22', 'GPIO1', 'GPIO3', 'GPIO21', 'GPIO19', 'GPIO18', 'GPIO5', 'GPIO17', 'GPIO16', 'GPIO4', 'GPIO2', 'GPIO15', 'GND2', '3V3'];
const PB = { x: 330, y: 190, w: 960, h: 380 };
const LINHAS = 'abcdefghij';

// Desenho de cada placa com bancada. Os pinos vêm do catálogo (`placas`); aqui só a geometria.
// `led` = pino do LED da própria placa (acende pelo estado da execução).
const DESENHO_PLACA = {
  'esp32-devkit-v1': { x: 60, y: 110, w: 170, h: 470, topo: 48, passo: 27, cor: '#1C1C1C', led: 'GPIO2', corLed: '#2B5BB8' },
  'arduino-uno': { x: 45, y: 80, w: 200, h: 540, topo: 150, passo: 23, cor: '#00878F', led: 'D13', corLed: '#E8B417' },
  'raspberry-pi-pico': { x: 60, y: 92, w: 200, h: 540, topo: 60, passo: 24, cor: '#1E7A3C', led: 'GP25', corLed: '#3CC46F' },
  // Mega 2560: 80 pinos em duas colunas (o conector duplo D22–D53 dividido em pares e ímpares).
  'arduino-mega': { x: 45, y: 40, w: 210, h: 612, topo: 42, passo: 13.4, cor: '#00878F', led: 'D13', corLed: '#E8B417' },
};
// DevKits novas da Espressif (S3, C3, C6): desenho genérico montado a partir do catálogo, com o
// nome do módulo e da placa na serigrafia. O LED delas é RGB (WS2812) e ainda não acende.
const VISUAL_PLACA = {
  'esp32-s3-devkitc-1': { modulo: 'ESP32-S3', nome: 'S3-DevKitC-1' },
  'esp32-c3-devkitm-1': { modulo: 'ESP32-C3', nome: 'C3-DevKitM-1' },
  'esp32-c6-devkitc-1': { modulo: 'ESP32-C6', nome: 'C6-DevKitC-1' },
};
function tipoDoDispositivo(id) {
  const d = estado && estado.dispositivos.find((x) => x.id === id);
  return d ? d.tipo : 'esp32-devkit-v1';
}
function infoPlaca(tipo) {
  return (catalogo && (catalogo.placas || []).find((x) => x.dispositivo === tipo)) || null;
}
// Geometria da placa: 27 px entre pinos até 16 por lado, 21 px acima disso (as DevKits do S3 têm 22).
function desenhoPlaca(tipo) {
  if (DESENHO_PLACA[tipo]) return DESENHO_PLACA[tipo];
  const info = infoPlaca(tipo);
  if (!info) return DESENHO_PLACA['esp32-devkit-v1'];
  const det = info.detalhes;
  const n = Math.max(info.pinos_esquerda.length, info.pinos_direita.length);
  const passo = n <= 16 ? 27 : 21;
  return {
    x: 60, y: 110, w: 170, h: 48 + (n - 1) * passo + 44, topo: 48, passo, cor: '#1C1C1C',
    led: det && det.led && !det.led_rgb ? det.led : null, corLed: '#5BC0EB',
    generico: true, visual: VISUAL_PLACA[tipo] || { modulo: tipo, nome: '' }, det,
  };
}
function pinosPlaca(tipo) {
  const p = infoPlaca(tipo);
  return p ? { esq: p.pinos_esquerda, dir: p.pinos_direita } : { esq: ESQ, dir: DIR };
}
function posPinoPlaca(n, tipo = 'esp32-devkit-v1') {
  const g = desenhoPlaca(tipo), l = pinosPlaca(tipo);
  let i = l.esq.indexOf(n);
  if (i >= 0) return { x: g.x + 16, y: g.y + g.topo + i * g.passo };
  i = l.dir.indexOf(n);
  if (i >= 0) return { x: g.x + g.w - 16, y: g.y + g.topo + i * g.passo };
  return null;
}
// O que está escrito na placa ao lado do pino.
function serigrafia(n, tipo = 'esp32-devkit-v1') {
  if (tipo === 'esp32-devkit-v1') {
    if (/^GND\d$/.test(n)) return 'GND';
    const especiais = { GPIO36: 'VP', GPIO39: 'VN', GPIO1: 'TX0', GPIO3: 'RX0', GPIO17: 'TX2', GPIO16: 'RX2' };
    if (especiais[n]) return especiais[n];
    return n.startsWith('GPIO') ? 'D' + n.slice(4) : n;
  }
  const g = desenhoPlaca(tipo), det = g.generico && g.det;
  if (!det) return /^GND\d$/.test(n) ? 'GND' : n.replace(/_\d+$/, '');
  if (det.uart0[0] === n) return 'TX';
  if (det.uart0[1] === n) return 'RX';
  const sem = n.replace(/_\d+$/, '').replace(/^(GND|NC)\d+$/, '$1');
  // DevKits novas da Espressif: só o número do GPIO.
  return sem.startsWith('GPIO') ? sem.slice(4) : sem;
}
function posFuro(nome) {
  const m = /^([a-j])(\d+)$/.exec(nome) || /^([tb][+-])(\d+)$/.exec(nome);
  if (!m) return null;
  const col = parseInt(m[2], 10);
  const x = 370 + (col - 1) * 30;
  const trilhas = { 't+': 212, 't-': 232, 'b+': 532, 'b-': 552 };
  if (trilhas[m[1]] !== undefined) return { x, y: trilhas[m[1]] };
  const i = LINHAS.indexOf(m[1]);
  return { x, y: i < 5 ? 272 + i * 20 : 402 + (i - 5) * 20 };
}

const PINOS_LOCAIS = {
  led: { A: [-6, 28], K: [6, 28] },
  resistor: { 1: [-38, 0], 2: [38, 0] },
  botao: { 1: [-18, 22], 2: [18, 22] },
  potenciometro: { GND: [-20, 34], SIG: [0, 34], VCC: [20, 34] },
  buzzer: { '+': [-8, 28], '-': [8, 28] },
  'led-rgb': { R: [-15, 30], COM: [-5, 30], G: [5, 30], B: [15, 30] },
  dht22: { VCC: [-15, 42], SDA: [-5, 42], NC: [5, 42], GND: [15, 42] },
  ssd1306: { GND: [-30, -44], VCC: [-10, -44], SCL: [10, -44], SDA: [30, -44] },
  'hc-sr04': { VCC: [-30, 34], TRIG: [-10, 34], ECHO: [10, 34], GND: [30, 34] },
  servo: { GND: [-48, -10], 'V+': [-48, 0], PWM: [-48, 10] },
  rele: { VCC: [-42, -12], GND: [-42, 0], IN: [-42, 12], NC: [42, -12], COM: [42, 0], NO: [42, 12] },
  ldr: { 1: [-6, 26], 2: [6, 26] },
  ntc: { 1: [-6, 24], 2: [6, 24] },
  'lcd1602-i2c': { GND: [-92, -15], VCC: [-92, -5], SDA: [-92, 5], SCL: [-92, 15] },
  'lcd2004-i2c': { GND: [-112, -15], VCC: [-112, -5], SDA: [-112, 5], SCL: [-112, 15] },
  neopixel: { VDD: [-15, 26], DOUT: [-5, 26], VSS: [5, 26], DIN: [15, 26] },
  mpu6050: { VCC: [-28, 26], GND: [-20, 26], SCL: [-12, 26], SDA: [-4, 26], XDA: [4, 26], XCL: [12, 26], AD0: [20, 26], INT: [28, 26] },
  sdcard: { CS: [-25, 36], SCK: [-15, 36], DI: [-5, 36], DO: [5, 36], VCC: [15, 36], GND: [25, 36] },
};
const OFFSET_ENCAIXE = { led: [0, -28], resistor: [0, 0], botao: [0, 0], 'led-rgb': [0, -30], ldr: [0, -26], ntc: [0, -24], buzzer: [0, -28], ssd1306: [0, 46], servo: [50, 0], rele: [44, 0], neopixel: [0, -26], mpu6050: [0, -26], sdcard: [0, -36], 'lcd1602-i2c': [92, 0], 'lcd2004-i2c': [112, 0] };

// Peças sem desenho próprio (as da fase 4 e as declarativas): caixa com o nome curto e os pinos
// do catálogo em fila embaixo, 10 px entre eles.
const CAIXA_GENERICA = {
  l298n: { w: 130, h: 60, nome: 'L298N', cor: '#C0392B' },
  'motor-dc': { w: 52, h: 52, nome: 'Motor', cor: '#8E9AA6', redondo: true },
  'motor-passo-28byj48': { w: 70, h: 70, nome: '28BYJ-48', cor: '#D4A72C', redondo: true },
  a4988: { w: 120, h: 44, nome: 'A4988', cor: '#2E7D32' },
  'touch-esp32': { w: 40, h: 40, nome: 'Toque', cor: '#B8BCC2' },
  'encoder-ky040': { w: 56, h: 56, nome: 'KY-040', cor: '#1F4E8C', redondo: true },
  'teclado-4x4': { w: 96, h: 104, nome: '', cor: '#2B2B2B' },
  'display-7seg': { w: 52, h: 74, nome: '', cor: '#1C1C1C' },
  'display-7seg-4': { w: 132, h: 62, nome: '', cor: '#1C1C1C' },
  bme280: { w: 60, h: 40, nome: 'BME280', cor: '#6A1B9A' },
  ds18b20: { w: 34, h: 40, nome: 'DS18B20', cor: '#1C1C1C' },
  'gps-neo6m': { w: 70, h: 54, nome: 'GPS', cor: '#1565C0' },
  uart: { w: 60, h: 40, nome: 'UART', cor: '#455A64' },
};
function caixaGenerica(tipo) {
  const c = CAIXA_GENERICA[tipo];
  if (c) return c;
  const tp = catalogo && catalogo.pecas.find((t) => t.id === tipo);
  const n = tp ? tp.pinos.length : 2;
  return { w: Math.max(44, n * 10 + 10), h: 36, nome: (tp ? tp.nome : tipo).split(' ')[0], cor: '#607D8B' };
}
function pinosLocais(tipo) {
  if (PINOS_LOCAIS[tipo]) return PINOS_LOCAIS[tipo];
  const tp = catalogo && catalogo.pecas.find((t) => t.id === tipo);
  if (!tp) return {};
  const c = caixaGenerica(tipo), n = tp.pinos.length, r = {};
  tp.pinos.forEach((nome, k) => { r[nome] = [(k - (n - 1) / 2) * 10, c.h / 2 + 10]; });
  return r;
}

function geometriaPeca(p) {
  const locais = pinosLocais(p.tipo);
  const nomes = Object.keys(locais);
  const enc = p.encaixe || {};
  const fixos = {};
  for (const n of nomes) if (enc[n]) { const f = posFuro(enc[n]); if (f) fixos[n] = f; }
  const lista = Object.values(fixos);
  let cx = p.x, cy = p.y, ang = (p.rotacao || 0) * Math.PI / 180;
  if (lista.length) {
    const off = OFFSET_ENCAIXE[p.tipo] || [0, -36];
    cx = lista.reduce((s, q) => s + q.x, 0) / lista.length + off[0];
    cy = lista.reduce((s, q) => s + q.y, 0) / lista.length + off[1];
    if (p.tipo === 'resistor' && fixos['1'] && fixos['2']) ang = Math.atan2(fixos['2'].y - fixos['1'].y, fixos['2'].x - fixos['1'].x);
  }
  const pinos = {};
  for (const n of nomes) {
    if (fixos[n]) { pinos[n] = fixos[n]; continue; }
    const [lx, ly] = locais[n];
    pinos[n] = { x: cx + lx * Math.cos(ang) - ly * Math.sin(ang), y: cy + lx * Math.sin(ang) + ly * Math.cos(ang) };
  }
  return { cx, cy, ang, pinos, encaixada: lista.length > 0 };
}

function posPonto(est, ponto, disp) {
  const i = ponto.indexOf(':');
  const dono = ponto.slice(0, i), pino = ponto.slice(i + 1);
  if (dono === 'placa') {
    const d = est && est.dispositivos.find((x) => x.id === disp);
    return posPinoPlaca(pino, d ? d.tipo : 'esp32-devkit-v1');
  }
  if (dono === 'protoboard') return posFuro(pino);
  const p = est && est.pecas.find((x) => x.id === dono);
  return p ? geometriaPeca(p).pinos[pino] || null : null;
}

function caminhoFio(a, b) {
  const k = 30 + Math.hypot(b.x - a.x, b.y - a.y) * 0.12;
  return `M${a.x} ${a.y} C${a.x} ${a.y - k} ${b.x} ${b.y - k} ${b.x} ${b.y}`;
}

// ---------------------------------------------------------------- SVG
function el(tag, attrs = {}, pai = null, texto = null) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== undefined && v !== null) e.setAttribute(k, v);
  if (texto !== null) e.textContent = texto;
  if (pai) pai.appendChild(e);
  return e;
}

const COR_FIO = { vermelho: '#D0342C', preto: '#222222', amarelo: '#E8B417', verde: '#2E9E5B', azul: '#2B5BB8', laranja: '#E86A17', branco: '#EEEEEE', roxo: '#7B4FB0', cinza: '#888888' };
const COR_LED = { vermelho: '#D0342C', verde: '#2E9E5B', azul: '#2B5BB8', amarelo: '#E8B417', branco: '#F2F2F2' };
const FAIXAS = ['#111', '#7B3F00', '#D0342C', '#E86A17', '#E8B417', '#2E9E5B', '#2B5BB8', '#7B4FB0', '#888', '#F5F5F5'];

function tipoDisp(id) {
  return catalogo && catalogo.dispositivos.find((t) => t.id === id);
}
function microcontroladores() {
  return estado ? estado.dispositivos.filter((d) => (tipoDisp(d.tipo) || {}).bancada) : [];
}

// ---------------------------------------------------------------- render
function renderizar() {
  conteudo.textContent = '';
  if (!estado) return;
  if (vista.tipo === 'bancada' && !estado.dispositivos.find((d) => d.id === vista.dispositivo)) vista = { tipo: 'mapa', dispositivo: null };
  if (vista.tipo === 'mapa') desenharMapa(); else desenharBancada(vista.dispositivo);
  atualizarBarra();
  atualizarPaleta();
  atualizarAvisos();
  if (typeof aoRenderizar === 'function') aoRenderizar();
}

function desenharMapa() {
  const porId = Object.fromEntries(estado.dispositivos.map((d) => [d.id, d]));
  for (const l of estado.links) {
    const a = porId[l.a], b = porId[l.b];
    if (!a || !b) continue;
    const g = el('g', { 'data-id': l.id, 'data-tipo': 'link' }, conteudo);
    el('line', { x1: a.x, y1: a.y, x2: b.x, y2: b.y, class: `link ${l.meio}` + (sel('link', l.id) ? ' selecionado' : ''), 'data-id': l.id }, g);
    el('text', { x: (a.x + b.x) / 2 + 6, y: (a.y + b.y) / 2 - 6, class: 'link-rotulo' }, g, l.meio === 'wifi' ? 'Wi-Fi' : 'cabo');
  }
  for (const d of estado.dispositivos) {
    const t = tipoDisp(d.tipo) || { categoria: 'rede', nome: d.tipo };
    const g = el('g', { class: `cartao ${t.categoria}` + (sel('dispositivo', d.id) || (linkPendente === d.id) ? ' selecionado' : ''), transform: `translate(${d.x} ${d.y})`, 'data-id': d.id, 'data-tipo': 'dispositivo' }, conteudo);
    if (t.categoria === 'nuvem') {
      el('path', { d: 'M-70 25 Q-95 25 -90 2 Q-95 -28 -55 -25 Q-40 -50 -5 -40 Q25 -55 45 -30 Q90 -30 85 0 Q95 25 65 25 Z', class: 'nuvem corpo' + (d.tipo === 'nuvem-rede-pc' ? ' lan' : '') }, g);
      el('text', { x: 0, y: -2, 'text-anchor': 'middle', style: 'font-weight:700' }, g, d.nome);
      el('text', { x: 0, y: 14, 'text-anchor': 'middle', class: 'tipo' }, g, t.nome);
      continue;
    }
    el('rect', { x: -88, y: -44, width: 176, height: 88, rx: 10, class: 'corpo' }, g);
    icone(g, t.categoria, d.tipo);
    el('text', { x: -40, y: -14, style: 'font-weight:700' }, g, d.nome);
    el('text', { x: -40, y: 3, class: 'tipo' }, g, t.nome.length > 22 ? t.nome.slice(0, 21) + '…' : t.nome);
    const ip = d.rede && d.rede.ip;
    const modo = d.rede && d.rede.modo === 'ponte' ? 'LAN (ponte)' : null;
    if (ip || modo || t.recebe_ip) el('text', { x: -40, y: 22, class: 'ip' }, g, ip || modo || 'sem IP');
    if (d.rede && d.rede.mac && t.categoria === 'microcontrolador') el('text', { x: -40, y: 36, class: 'tipo', style: 'font-size:9px' }, g, d.rede.mac);
  }
}

function icone(g, categoria, tipo) {
  const i = el('g', { transform: 'translate(-68 -2)' }, g);
  if (categoria === 'microcontrolador') {
    el('rect', { x: -14, y: -20, width: 28, height: 40, rx: 3, fill: '#1C1C1C' }, i);
    el('rect', { x: -9, y: -15, width: 18, height: 14, fill: '#B8BCC2' }, i);
    for (let k = 0; k < 4; k++) { el('rect', { x: -18, y: -14 + k * 9, width: 4, height: 3, fill: '#C9A227' }, i); el('rect', { x: 14, y: -14 + k * 9, width: 4, height: 3, fill: '#C9A227' }, i); }
  } else if (tipo === 'roteador-wifi') {
    el('rect', { x: -16, y: 2, width: 32, height: 14, rx: 3, fill: '#2B5BB8' }, i);
    el('line', { x1: -9, y1: 2, x2: -13, y2: -16, stroke: '#2B5BB8', 'stroke-width': 3 }, i);
    el('line', { x1: 9, y1: 2, x2: 13, y2: -16, stroke: '#2B5BB8', 'stroke-width': 3 }, i);
  } else if (tipo === 'switch') {
    el('rect', { x: -18, y: -8, width: 36, height: 16, rx: 3, fill: '#2B5BB8' }, i);
    for (let k = 0; k < 4; k++) el('rect', { x: -14 + k * 8, y: -3, width: 5, height: 6, fill: '#fff' }, i);
  } else if (categoria === 'servidor') {
    for (let k = 0; k < 3; k++) el('rect', { x: -14, y: -18 + k * 13, width: 28, height: 10, rx: 2, fill: '#7B4FB0' }, i);
  } else if (tipo === 'celular') {
    el('rect', { x: -10, y: -18, width: 20, height: 36, rx: 4, fill: '#2E9E5B' }, i);
    el('rect', { x: -7, y: -13, width: 14, height: 24, fill: '#fff' }, i);
  } else {
    el('rect', { x: -16, y: -16, width: 32, height: 22, rx: 2, fill: '#2E9E5B' }, i);
    el('rect', { x: -5, y: 6, width: 10, height: 8, fill: '#2E9E5B' }, i);
  }
}

function desenharBancada(id) {
  // protoboard
  el('rect', { x: PB.x, y: PB.y, width: PB.w, height: PB.h, rx: 10, class: 'protoboard' }, conteudo);
  for (const [y, c] of [[202, 'trilha-pos'], [242, 'trilha-neg'], [522, 'trilha-pos'], [562, 'trilha-neg']]) el('line', { x1: 355, y1: y, x2: 1255, y2: y, class: c }, conteudo);
  el('rect', { x: 345, y: 372, width: 920, height: 10, fill: '#E9E9E2' }, conteudo);
  for (let c = 1; c <= 30; c++) {
    for (const r of ['t+', 't-', ...LINHAS, 'b+', 'b-']) {
      const nome = r + c, p = posFuro(nome);
      el('rect', { x: p.x - 3.5, y: p.y - 3.5, width: 7, height: 7, rx: 1, class: 'furo' + (fioPendente === 'protoboard:' + nome ? ' marcado' : ''), 'data-ponto': 'protoboard:' + nome }, conteudo).appendChild(titulo(nome));
    }
    if (c === 1 || c % 5 === 0) { el('text', { x: 370 + (c - 1) * 30, y: 258, class: 'rotulo-pb', 'text-anchor': 'middle' }, conteudo, c); el('text', { x: 370 + (c - 1) * 30, y: 508, class: 'rotulo-pb', 'text-anchor': 'middle' }, conteudo, c); }
  }
  for (let i = 0; i < 10; i++) { const p = posFuro(LINHAS[i] + 1); el('text', { x: 352, y: p.y + 3, class: 'rotulo-pb', 'text-anchor': 'middle' }, conteudo, LINHAS[i]); }

  desenharPlaca(tipoDoDispositivo(id));

  // peças
  for (const p of estado.pecas.filter((x) => x.dispositivo === id)) desenharPeca(p);

  // fios (por cima das peças, como jumpers de verdade)
  for (const f of estado.fios.filter((x) => x.dispositivo === id)) {
    const a = posPonto(estado, f.de, f.dispositivo), b = posPonto(estado, f.para, f.dispositivo);
    if (!a || !b) continue;
    const cor = COR_FIO[f.cor] || f.cor || '#E8B417';
    el('path', { d: caminhoFio(a, b), class: 'fio' + (sel('fio', f.id) ? ' selecionado' : ''), stroke: cor, 'data-id': f.id, 'data-tipo': 'fio' }, conteudo).appendChild(titulo(`${f.id}: ${f.de} → ${f.para}`));
    for (const q of [a, b]) el('rect', { x: q.x - 3, y: q.y - 7, width: 6, height: 9, class: 'ponta-fio', fill: cor }, conteudo);
  }
}

// Placa do microcontrolador (ESP32 DevKit V1, ESP32-S3/C3/C6 DevKit, Arduino Uno ou Raspberry Pi
// Pico), desenhada na vertical à esquerda da protoboard, com a serigrafia dos pinos e o LED da placa.
function desenharPlaca(tipo) {
  const g = desenhoPlaca(tipo);
  const { x, y, w, h } = g;
  const grupo = el('g', { class: 'placa', 'data-placa': tipo }, conteudo);
  el('rect', { x, y, width: w, height: h, rx: 8, fill: g.cor, class: 'placa-corpo' }, grupo);
  // tamanho e cor da letra vão no style: a regra .placa-texto do CSS venceria os atributos
  const txt = (tx, ty, t, { tam, negrito, fill, ...extra } = {}) => el('text', {
    x: tx, y: ty, class: 'placa-texto', 'text-anchor': 'middle', ...extra,
    style: `${tam ? `font-size:${tam}px;` : ''}${negrito ? 'font-weight:700;' : ''}${fill ? `fill:${fill};` : ''}`,
  }, grupo, t);
  if (tipo === 'arduino-uno') {
    el('rect', { x: x + 18, y: y - 12, width: 54, height: 44, rx: 2, fill: '#B8BCC2' }, grupo);
    el('rect', { x: x + 128, y: y - 8, width: 50, height: 36, rx: 3, fill: '#1C1C1C' }, grupo);
    txt(x + w / 2, y + 90, 'UNO', { tam: 30, negrito: true });
    txt(x + w / 2, y + 112, 'ARDUINO', { tam: 11 });
    el('rect', { x: x + 75, y: y + 240, width: 50, height: 190, rx: 3, fill: '#1C1C1C' }, grupo);
    for (let k = 0; k < 14; k++) {
      el('rect', { x: x + 70, y: y + 247 + k * 13, width: 5, height: 4, fill: '#B8BCC2' }, grupo);
      el('rect', { x: x + 125, y: y + 247 + k * 13, width: 5, height: 4, fill: '#B8BCC2' }, grupo);
    }
    txt(x + w / 2, y + 340, 'ATmega328P', { tam: 8, transform: `rotate(-90 ${x + w / 2} ${y + 340})` });
    el('rect', { x: x + 70, y: y + 470, width: 60, height: 22, rx: 3, fill: '#D9D9D4' }, grupo);
    txt(x + 100, y + 485, 'RESET', { tam: 8, fill: '#333' });
    txt(x + w - 52, y + 62, 'L', { tam: 9 });
  } else if (tipo === 'arduino-mega') {
    el('rect', { x: x + 22, y: y - 12, width: 54, height: 40, rx: 2, fill: '#B8BCC2' }, grupo);
    el('rect', { x: x + 134, y: y - 8, width: 50, height: 32, rx: 3, fill: '#1C1C1C' }, grupo);
    txt(x + w / 2, y + 150, 'MEGA', { tam: 26, negrito: true });
    txt(x + w / 2, y + 168, '2560', { tam: 12 });
    txt(x + w / 2, y + 186, 'ARDUINO', { tam: 10 });
    el('rect', { x: x + w / 2 - 30, y: y + 260, width: 60, height: 60, rx: 3, fill: '#1C1C1C' }, grupo);
    txt(x + w / 2, y + 294, 'ATmega2560', { tam: 7 });
    el('rect', { x: x + w / 2 - 30, y: y + 520, width: 60, height: 20, rx: 3, fill: '#D9D9D4' }, grupo);
    txt(x + w / 2, y + 534, 'RESET', { tam: 8, fill: '#333' });
    txt(x + w / 2 + 22, y + 64, 'L', { tam: 9 });
  } else if (tipo === 'raspberry-pi-pico') {
    el('rect', { x: x + w / 2 - 20, y: y - 10, width: 40, height: 22, rx: 3, fill: '#B8BCC2' }, grupo);
    el('rect', { x: x + w / 2 - 28, y: y + 220, width: 56, height: 56, rx: 3, fill: '#1C1C1C' }, grupo);
    txt(x + w / 2, y + 252, 'RP2040', { tam: 9 });
    el('rect', { x: x + w / 2 - 11, y: y + 120, width: 22, height: 16, rx: 2, fill: '#F2F2F2' }, grupo);
    txt(x + w / 2, y + 150, 'BOOTSEL', { tam: 7 });
    txt(x + w / 2, y + 380, 'Raspberry Pi', { tam: 10 });
    txt(x + w / 2, y + 396, 'Pico', { tam: 16, negrito: true });
    txt(x + w / 2, y + 32, 'LED', { tam: 8 });
  } else if (g.generico) {
    // DevKit nova da Espressif: módulo, nome deitado, LED (RGB), botão BOOT e conector USB.
    const v = g.visual, det = g.det, meio = x + w / 2;
    el('rect', { x: meio - 23, y: y + 14, width: 46, height: 120, rx: 3, class: 'placa-modulo' }, grupo);
    txt(meio, y + 80, v.modulo, { fill: '#333', tam: v.modulo.length > 6 ? 8 : null });
    txt(meio + 3, y + h - 90, v.nome, { 'text-anchor': 'start', transform: `rotate(-90 ${meio + 3} ${y + h - 90})` });
    if (det && det.led) {
      el('rect', { x: meio - 18, y: y + 150, width: 10, height: 10, rx: 2, class: 'placa-led', fill: det.led_rgb ? '#F2F2F2' : '#5BC0EB', stroke: '#888' }, grupo)
        .appendChild(titulo(`LED${det.led_rgb ? ' RGB (WS2812)' : ''} da placa: ${det.led}`));
      txt(meio - 13, y + 172, det.led_rgb ? 'RGB' : 'LED', { tam: 7 });
      // LED RGB: pintado com a cor do último quadro WS2812 (execucao.js)
      if (det.led_rgb) el('g', { 'data-vivo': 'placa-rgb', transform: `translate(${meio - 13} ${y + 155})` }, grupo);
    }
    if (det && det.botao_boot) {
      el('rect', { x: meio + 6, y: y + 148, width: 14, height: 14, rx: 2, fill: '#C8C8C8', class: 'placa-botao' }, grupo)
        .appendChild(titulo(`Botão BOOT: ${det.botao_boot} (em GND no boot = modo de gravação)`));
      el('circle', { cx: meio + 13, cy: y + 155, r: 4, fill: '#333' }, grupo);
      txt(meio + 13, y + 172, 'BOOT', { tam: 7 });
    }
    el('rect', { x: meio - 18, y: y + h - 18, width: 36, height: 22, rx: 3, fill: '#9AA0A6' }, grupo);
  } else {
    el('rect', { x: x + 62, y: y + 14, width: 46, height: 120, rx: 3, class: 'placa-modulo' }, grupo);
    txt(x + 85, y + 80, 'ESP32', { fill: '#333' });
    txt(x + 85, y + 300, 'DevKit V1');
    el('rect', { x: x + 67, y: y + h - 18, width: 36, height: 22, rx: 3, fill: '#9AA0A6' }, grupo);
    txt(x + 85, y + 412, 'GPIO2', { tam: 8 });
  }
  // LED da placa: o grupo `vivo` é redesenhado a cada estado da execução (execucao.js)
  if (g.led) el('g', { 'data-vivo': 'placa', 'data-led': g.led, transform: `translate(${posLedPlaca(tipo).x} ${posLedPlaca(tipo).y})` }, grupo);
  const l = pinosPlaca(tipo);
  for (const [lista, esq] of [[l.esq, true], [l.dir, false]]) {
    for (const n of lista) {
      const p = posPinoPlaca(n, tipo);
      el('text', { x: esq ? p.x + 12 : p.x - 12, y: p.y + 3.5, class: 'placa-texto', 'text-anchor': esq ? 'start' : 'end', style: g.passo < 16 ? 'font-size:8px;' : null }, grupo, serigrafia(n, tipo));
      el('circle', { cx: p.x, cy: p.y, r: g.passo < 16 ? 4 : g.passo < 27 ? 4.5 : 5, class: 'pino' + (fioPendente === 'placa:' + n ? ' marcado' : ''), 'data-ponto': 'placa:' + n, 'data-pino': n }, grupo).appendChild(titulo(n));
    }
  }
}
function posLedPlaca(tipo) {
  const g = desenhoPlaca(tipo);
  if (tipo === 'arduino-uno') return { x: g.x + g.w - 52, y: g.y + 72 };
  if (tipo === 'raspberry-pi-pico') return { x: g.x + g.w / 2, y: g.y + 42 };
  if (tipo === 'arduino-mega') return { x: g.x + g.w / 2 + 22, y: g.y + 74 };
  if (g.generico) return { x: g.x + g.w / 2 - 13, y: g.y + 155 };
  return { x: g.x + 85, y: g.y + 398 };
}

function titulo(t) {
  const e = document.createElementNS(NS, 'title');
  e.textContent = t;
  return e;
}

function desenharPeca(p) {
  const geo = geometriaPeca(p);
  const g = el('g', { class: 'peca' + (sel('peca', p.id) ? ' selecionado' : ''), 'data-id': p.id, 'data-tipo': 'peca', 'data-encaixada': geo.encaixada ? '1' : '' }, conteudo);
  for (const q of Object.values(geo.pinos)) el('line', { x1: geo.cx, y1: geo.cy, x2: q.x, y2: q.y, class: 'perna' }, g);
  const c = el('g', { transform: `translate(${geo.cx} ${geo.cy}) rotate(${geo.ang * 180 / Math.PI})` }, g);
  const pr = p.propriedades || {};
  const corpo = (tag, a) => el(tag, { ...a, class: 'corpo-peca' }, c);
  switch (p.tipo) {
    case 'led':
      // apagado: cor da lente escurecida; aceso: o grupo vivo pinta por cima (execucao.js)
      corpo('circle', { r: 11, fill: '#3A3A3A', stroke: '#00000033', 'stroke-width': 1 });
      el('circle', { r: 11, fill: COR_LED[pr.cor] || pr.cor || '#D0342C', opacity: 0.5 }, c);
      el('rect', { x: -12, y: 8, width: 24, height: 4, fill: COR_LED[pr.cor] || '#D0342C' }, c);
      break;
    case 'resistor': {
      corpo('rect', { x: -24, y: -7, width: 48, height: 14, rx: 6, fill: '#D9C29A', stroke: '#B89F70' });
      const ohms = Math.max(1, Math.round(pr.ohms || 220));
      const dig = String(ohms);
      const faixas = [dig[0] | 0, (dig[1] || '0') | 0, Math.max(0, dig.length - 2)];
      faixas.forEach((v, k) => el('rect', { x: -15 + k * 8, y: -7, width: 4, height: 14, fill: FAIXAS[v] || '#111' }, c));
      el('rect', { x: 12, y: -7, width: 4, height: 14, fill: '#C9A227' }, c);
      break;
    }
    case 'botao':
      corpo('rect', { x: -16, y: -16, width: 32, height: 32, rx: 3, fill: '#2F2F2F' });
      el('circle', { r: 9, fill: '#6B6B6B' }, c);
      break;
    case 'potenciometro': {
      corpo('circle', { r: 20, fill: '#2B5BB8' });
      el('circle', { r: 8, fill: '#DDE3EA' }, c);
      const a = (-135 + 270 * (pr.posicao ?? 0.5)) * Math.PI / 180;
      el('line', { x1: 0, y1: 0, x2: 14 * Math.sin(a), y2: -14 * Math.cos(a), stroke: '#fff', 'stroke-width': 3 }, c);
      break;
    }
    case 'buzzer':
      corpo('circle', { r: 16, fill: '#1F1F1F' });
      el('circle', { r: 3, fill: '#555' }, c);
      el('text', { x: -12, y: -8, fill: '#fff', 'font-size': 10 }, c, '+');
      break;
    case 'led-rgb':
      corpo('circle', { r: 12, fill: '#F2F2F2', stroke: '#BBBBBB' });
      break;
    case 'dht22':
      corpo('rect', { x: -18, y: -26, width: 36, height: 50, rx: 3, fill: '#F4F4F4', stroke: '#CFCFCF' });
      for (let k = 0; k < 4; k++) el('rect', { x: -12, y: -20 + k * 10, width: 24, height: 5, fill: '#DADADA' }, c);
      break;
    case 'ssd1306':
      corpo('rect', { x: -50, y: -36, width: 100, height: 72, rx: 4, fill: '#1E4E8C' });
      el('rect', { x: -42, y: -24, width: 84, height: 44, fill: '#0A0A0A' }, c);
      el('text', { x: 0, y: 4, fill: '#5BC0EB', 'font-size': 11, 'text-anchor': 'middle' }, c, 'OLED 128x64');
      break;
    case 'hc-sr04':
      corpo('rect', { x: -54, y: -22, width: 108, height: 44, rx: 3, fill: '#1E5AA8' });
      el('circle', { cx: -28, r: 15, fill: '#C8CCD0' }, c);
      el('circle', { cx: 28, r: 15, fill: '#C8CCD0' }, c);
      break;
    case 'servo':
      corpo('rect', { x: -32, y: -18, width: 64, height: 36, rx: 4, fill: '#2B5BB8' });
      el('rect', { x: -40, y: -6, width: 8, height: 12, fill: '#2B5BB8' }, c);
      el('rect', { x: 32, y: -6, width: 8, height: 12, fill: '#2B5BB8' }, c);
      break;
    case 'rele':
      corpo('rect', { x: -36, y: -24, width: 72, height: 48, rx: 3, fill: '#1E5AA8' });
      el('rect', { x: -20, y: -16, width: 34, height: 32, fill: '#1C1C1C' }, c);
      el('rect', { x: 22, y: -18, width: 12, height: 36, rx: 2, fill: '#2F7D3A' }, c);
      break;
    case 'ntc':
      corpo('circle', { r: 8, fill: '#1F1F1F' });
      el('text', { x: 0, y: 3, fill: '#E8B417', 'font-size': 7, 'text-anchor': 'middle' }, c, 'NTC');
      break;
    case 'lcd1602-i2c':
    case 'lcd2004-i2c': {
      const grande = p.tipo === 'lcd2004-i2c';
      const w = grande ? 216 : 176, hh = grande ? 92 : 62;
      corpo('rect', { x: -w / 2, y: -hh / 2, width: w, height: hh, rx: 4, fill: '#2E7D32' });
      el('rect', { x: -w / 2 + 10, y: -hh / 2 + 8, width: w - 20, height: hh - 16, rx: 2, fill: '#9BC53D' }, c);
      el('rect', { x: -w / 2 - 6, y: -20, width: 10, height: 40, fill: '#1C1C1C' }, c);
      break;
    }
    case 'neopixel': {
      const n = Math.max(1, Math.min(16, Math.round(pr.pixels || 1)));
      const larg = Math.max(30, n * 18 + 6);
      corpo('rect', { x: -larg / 2, y: -16, width: larg, height: 32, rx: 3, fill: '#1C1C1C' });
      for (let k = 0; k < n; k++) el('rect', { x: -larg / 2 + 5 + k * 18, y: -7, width: 14, height: 14, rx: 2, fill: '#F2F2F2' }, c);
      break;
    }
    case 'mpu6050':
      corpo('rect', { x: -34, y: -20, width: 68, height: 40, rx: 3, fill: '#1E5AA8' });
      el('rect', { x: -9, y: -9, width: 18, height: 18, fill: '#1C1C1C' }, c);
      el('text', { x: 0, y: -12, fill: '#fff', 'font-size': 7, 'text-anchor': 'middle' }, c, 'MPU6050');
      break;
    case 'sdcard':
      corpo('rect', { x: -32, y: -30, width: 64, height: 60, rx: 3, fill: '#1E5AA8' });
      el('rect', { x: -18, y: -24, width: 36, height: 30, rx: 2, fill: '#B8BCC2' }, c);
      el('text', { x: 0, y: 20, fill: '#fff', 'font-size': 8, 'text-anchor': 'middle' }, c, 'microSD');
      break;
    case 'ldr':
      corpo('circle', { r: 9, fill: '#E8B417', stroke: '#A07C10' });
      el('path', { d: 'M-6 -2 L-3 2 L0 -2 L3 2 L6 -2', stroke: '#7B3F00', fill: 'none', 'stroke-width': 1.5 }, c);
      break;
    default: {
      const k = caixaGenerica(p.tipo);
      if (k.redondo) corpo('circle', { r: k.w / 2, fill: k.cor });
      else corpo('rect', { x: -k.w / 2, y: -k.h / 2, width: k.w, height: k.h, rx: 4, fill: k.cor });
      if (p.tipo === 'teclado-4x4') {
        const teclas = '123A456B789C*0#D';
        for (let i = 0; i < 16; i++) {
          const tx = -36 + (i % 4) * 24, ty = -40 + Math.floor(i / 4) * 24;
          el('rect', { x: tx - 9, y: ty - 9, width: 18, height: 18, rx: 3, fill: /[A-D]/.test(teclas[i]) ? '#C0392B' : '#3F6FB5' }, c);
          el('text', { x: tx, y: ty + 4, class: 'valor-vivo', 'text-anchor': 'middle', fill: '#fff' }, c, teclas[i]);
        }
      } else if (p.tipo === 'display-7seg' || p.tipo === 'display-7seg-4') {
        // segmentos apagados; os acesos vêm do estado da execução (execucao.js)
        const nd = p.tipo === 'display-7seg' ? 1 : 4;
        for (let d = 0; d < nd; d++) desenharDigito7(c, (d - (nd - 1) / 2) * 30, 0, 0, '#3A1414');
      } else if (k.nome) {
        el('text', { x: 0, y: k.redondo ? 4 : -k.h / 2 + 13, class: 'valor-vivo', 'text-anchor': 'middle', fill: '#fff' }, c, k.nome);
      }
    }
  }
  // parte que muda com a execução (brilho do LED, tela, ângulo do servo…): execucao.js
  const vivo = el('g', { 'data-vivo': p.id }, c);
  if (typeof desenharVivo === 'function') desenharVivo(p, vivo);
  for (const [n, q] of Object.entries(geo.pinos)) {
    const ponto = `${p.id}:${n}`;
    el('circle', { cx: q.x, cy: q.y, r: 3.5, class: 'pino' + (fioPendente === ponto ? ' marcado' : ''), 'data-ponto': ponto }, g).appendChild(titulo(ponto));
  }
  const acima = { ssd1306: 44, 'lcd1602-i2c': 38, 'lcd2004-i2c': 54, sdcard: 38 }[p.tipo] || (PINOS_LOCAIS[p.tipo] ? 30 : caixaGenerica(p.tipo).h / 2 + 8);
  el('text', { x: geo.cx, y: geo.cy - acima, class: 'rotulo-peca', 'text-anchor': 'middle' }, g, p.id);
}

// Um dígito de 7 segmentos centrado em (x, y). `mascara`: bit 7 = a … bit 1 = g, bit 0 = dp.
const SEGMENTOS_7 = [[-8, -20, 16, 4], [8, -18, 4, 16], [8, 2, 4, 16], [-8, 18, 16, 4], [-12, 2, 4, 16], [-12, -18, 4, 16], [-8, -1, 16, 4]];
function desenharDigito7(g, x, y, mascara, cor) {
  SEGMENTOS_7.forEach(([sx, sy, w, h], i) => {
    const aceso = (mascara >> (7 - i)) & 1;
    el('rect', { x: x + sx, y: y + sy, width: w, height: h, rx: 1.5, fill: aceso ? '#FF3B30' : cor, class: aceso ? 'segmento aceso' : 'segmento' }, g);
  });
  const dp = mascara & 1;
  el('circle', { cx: x + 15, cy: y + 21, r: 2, fill: dp ? '#FF3B30' : cor }, g);
}

function sel(tipo, id) {
  return selecionado && selecionado.tipo === tipo && selecionado.id === id;
}

// ---------------------------------------------------------------- painéis
function atualizarBarra() {
  $('#nome-lab').textContent = estado.nome;
  const s = $('#sel-bancada');
  const atual = vista.tipo === 'bancada' ? vista.dispositivo : '';
  s.textContent = '';
  const o0 = document.createElement('option');
  o0.value = '';
  o0.textContent = 'Bancada…';
  s.appendChild(o0);
  for (const d of microcontroladores()) {
    const o = document.createElement('option');
    o.value = d.id;
    o.textContent = `Bancada: ${d.nome}`;
    s.appendChild(o);
  }
  s.value = atual;
  s.classList.toggle('ativa', vista.tipo === 'bancada');
  $('#btn-mapa').classList.toggle('ativa', vista.tipo === 'mapa');
}

function atualizarPaleta() {
  if (!catalogo) return;
  const lista = $('#lista-paleta');
  lista.textContent = '';
  if (vista.tipo === 'mapa') {
    $('#titulo-paleta').textContent = 'Dispositivos';
    for (const t of catalogo.dispositivos) {
      const b = document.createElement('button');
      b.textContent = t.nome;
      b.title = t.descricao;
      b.onclick = () => comando({ acao: 'dispositivo_adicionar', tipo: t.id });
      lista.appendChild(b);
    }
    $('#dica-paleta').textContent = 'Arraste para mover. Shift+clique em dois dispositivos liga a rede. Duplo clique num microcontrolador abre a bancada. Delete remove; Ctrl+Z desfaz.';
  } else {
    $('#titulo-paleta').textContent = 'Peças';
    for (const t of catalogo.pecas) {
      const b = document.createElement('button');
      b.textContent = t.nome;
      b.title = t.descricao;
      b.onclick = () => comando({ acao: 'peca_adicionar', dispositivo: vista.dispositivo, tipo: t.id });
      lista.appendChild(b);
    }
    $('#dica-paleta').textContent = 'Clique num pino ou furo e depois em outro para ligar um fio. Arraste peças soltas. Com o firmware rodando, segure o botão para apertá-lo. Delete remove; Ctrl+Z desfaz.';
  }
}

function atualizarAvisos() {
  const ul = $('#avisos');
  ul.textContent = '';
  const avisos = estado.avisos || [];
  $('#n-avisos').textContent = avisos.length;
  for (const a of avisos) {
    const li = document.createElement('li');
    li.className = a.nivel;
    li.textContent = a.mensagem;
    li.onclick = () => {
      const d = estado.dispositivos.find((x) => x.id === a.dispositivo);
      if (d && (tipoDisp(d.tipo) || {}).bancada) vista = { tipo: 'bancada', dispositivo: d.id };
      if (a.alvo && !a.alvo.startsWith('placa:')) selecionado = { tipo: 'peca', id: a.alvo };
      renderizar();
    };
    ul.appendChild(li);
  }
}

function registrar(ev) {
  const li = document.createElement('li');
  const q = document.createElement('span');
  q.className = 'quem ' + ev.ator;
  q.textContent = ev.ator === 'agente' ? 'IA' : 'Você';
  li.appendChild(q);
  li.appendChild(document.createTextNode(ev.mensagem));
  const ol = $('#atividade');
  ol.insertBefore(li, ol.firstChild);
  while (ol.children.length > 200) ol.removeChild(ol.lastChild);
}

function toast(msg) {
  const t = $('#toast');
  t.textContent = msg;
  t.classList.remove('oculto');
  clearTimeout(toast.h);
  toast.h = setTimeout(() => t.classList.add('oculto'), 4000);
}

function statusAgente(texto, ativo) {
  const s = $('#status-agente');
  s.textContent = texto;
  s.title = texto;
  s.classList.toggle('ativo', ativo);
}

// ---------------------------------------------------------------- cursor do agente
// Esconde/mostra elementos SVG pela classe e também pelo atributo display (alguns renderizadores
// de SVG ignoram regras de classe CSS).
function mostrar(e, sim) {
  e.classList.toggle('oculto', !sim);
  if (sim) e.removeAttribute('display'); else e.setAttribute('display', 'none');
}
const esperar = (ms) => new Promise((r) => setTimeout(r, ms));
const suave = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
function velocidade() {
  return parseFloat($('#velocidade').value);
}
function colocarCursor(p) {
  posCursor = { x: p.x, y: p.y };
  cursor.setAttribute('transform', `translate(${p.x} ${p.y})`);
}
function animar(dur, passo) {
  return new Promise((ok) => {
    if (dur <= 0) { passo(1); ok(); return; }
    const t0 = performance.now();
    const f = (agora) => {
      const t = Math.min(1, (agora - t0) / dur);
      passo(t);
      if (t < 1) requestAnimationFrame(f); else ok();
    };
    requestAnimationFrame(f);
  });
}
async function moverCursor(p, v) {
  mostrar(cursor, true);
  const de = { ...posCursor };
  const dist = Math.hypot(p.x - de.x, p.y - de.y);
  const dur = Math.min(900, Math.max(250, dist * 1.1)) * v;
  await animar(dur, (t) => { const k = suave(t); colocarCursor({ x: de.x + (p.x - de.x) * k, y: de.y + (p.y - de.y) * k }); });
}
async function clicar(v) {
  const c = el('circle', { cx: posCursor.x, cy: posCursor.y, r: 4, class: 'clique' });
  tela.insertBefore(c, cursor);
  await animar(320 * v, (t) => { c.setAttribute('r', 4 + 20 * t); c.setAttribute('opacity', 1 - t); });
  c.remove();
}
async function falar(texto, v) {
  mostrar(cursor, true);
  const balao = $('#balao');
  const linhas = [];
  let atual = '';
  for (const palavra of texto.split(/\s+/)) {
    if ((atual + ' ' + palavra).trim().length > 52) { linhas.push(atual.trim()); atual = palavra; } else atual += ' ' + palavra;
  }
  if (atual.trim()) linhas.push(atual.trim());
  const t = balao.querySelector('text');
  t.textContent = '';
  const h = linhas.length * 18 + 16;
  const w = Math.max(...linhas.map((l) => l.length)) * 7.4 + 26;
  const x = posCursor.x + w + 30 > 1400 ? -w - 10 : 20; // perto da borda, abre para a esquerda
  t.setAttribute('y', -h - 4 + 20);
  linhas.forEach((l, i) => el('tspan', { x: x + 12, dy: i === 0 ? 0 : 18 }, t, l));
  const r = balao.querySelector('rect');
  r.setAttribute('x', x);
  r.setAttribute('y', -h - 8);
  r.setAttribute('height', h);
  r.setAttribute('width', w);
  mostrar(balao, true);
  await esperar(Math.max(1400, texto.length * 45) * Math.max(v, 0.4));
  mostrar(balao, false);
}

// Cursor do agente sobre a parte HTML (barra de execução, serial). Sai de onde o cursor do SVG
// está, vai até o controle, "clica" e devolve a posição ao cursor do SVG.
const CONTROLES = {
  firmware_carregar: '#btn-firmware', compilar: '#btn-compilar', executar: '#btn-executar',
  pausar: '#btn-pausar', reiniciar: '#btn-reiniciar', serial_escrever: '#serial-entrada',
};
// Conversão entre coordenadas da tela (px) e do desenho (viewBox 1400 x 800, xMidYMid meet),
// calculada pelo retângulo do SVG (não depende de getScreenCTM).
function escalaTela() {
  const r = tela.getBoundingClientRect();
  const k = Math.min(r.width / 1400, r.height / 800) || 1;
  return { k, x: r.left + (r.width - 1400 * k) / 2, y: r.top + (r.height - 800 * k) / 2 };
}
function svgParaTela(p) {
  const e = escalaTela();
  return { x: e.x + p.x * e.k, y: e.y + p.y * e.k };
}
function telaParaSvg(p) {
  const e = escalaTela();
  return { x: (p.x - e.x) / e.k, y: (p.y - e.y) / e.k };
}
async function animarControle(id, v) {
  const alvo = $(CONTROLES[id] || '#btn-executar');
  if (id === 'serial_escrever' && typeof mostrarAbaInferior === 'function') mostrarAbaInferior('serial');
  if (!alvo || !alvo.getBoundingClientRect) return;
  const r = alvo.getBoundingClientRect();
  const fim = { x: r.left + Math.min(r.width / 2, 40), y: r.top + r.height / 2 };
  const ini = cursor.classList.contains('oculto') ? { x: fim.x - 160, y: fim.y + 220 } : svgParaTela(posCursor);
  const ch = $('#cursor-html');
  mostrar(cursor, false);
  ch.classList.remove('oculto');
  const pos = (p) => { ch.style.left = `${p.x}px`; ch.style.top = `${p.y}px`; };
  pos(ini);
  const dist = Math.hypot(fim.x - ini.x, fim.y - ini.y);
  await animar(Math.min(900, Math.max(250, dist * 1.1)) * v, (t) => { const k = suave(t); pos({ x: ini.x + (fim.x - ini.x) * k, y: ini.y + (fim.y - ini.y) * k }); });
  const onda = document.createElement('div');
  onda.className = 'onda-html';
  onda.style.left = `${fim.x}px`;
  onda.style.top = `${fim.y}px`;
  document.body.appendChild(onda);
  alvo.classList.add('acionado');
  await animar(320 * v, (t) => { const s = 8 + 40 * t; onda.style.width = onda.style.height = `${s}px`; onda.style.opacity = `${1 - t}`; });
  onda.remove();
  await esperar(260 * v);
  alvo.classList.remove('acionado');
  ch.classList.add('oculto');
  posCursor = telaParaSvg(fim);
  colocarCursor(posCursor);
}

function posAlvo(alvo, est) {
  if (!est || !alvo) return null;
  if (alvo.tipo === 'dispositivo') { const d = est.dispositivos.find((x) => x.id === alvo.id); return d ? { x: d.x, y: d.y } : null; }
  if (alvo.tipo === 'peca') { const p = est.pecas.find((x) => x.id === alvo.id); if (!p) return null; const g = geometriaPeca(p); return { x: g.cx, y: g.cy }; }
  if (alvo.tipo === 'pino' && vista.tipo === 'bancada') return posPinoPlaca(alvo.id, tipoDoDispositivo(vista.dispositivo));
  return null;
}
function extremos(alvo, est) {
  if (!est) return null;
  if (alvo.tipo === 'fio') {
    const f = est.fios.find((x) => x.id === alvo.id);
    if (!f) return null;
    const a = posPonto(est, f.de, f.dispositivo), b = posPonto(est, f.para, f.dispositivo);
    return a && b ? { a, b } : null;
  }
  if (alvo.tipo === 'link') {
    const l = est.links.find((x) => x.id === alvo.id);
    if (!l) return null;
    const a = est.dispositivos.find((d) => d.id === l.a), b = est.dispositivos.find((d) => d.id === l.b);
    return a && b ? { a: { x: a.x, y: a.y }, b: { x: b.x, y: b.y } } : null;
  }
  return null;
}
async function desenharTracado(alvo, caminho, v) {
  const e = conteudo.querySelector(`[data-id="${alvo.id}"]${alvo.tipo === 'link' ? ' line' : ''}`);
  if (!e || !e.getTotalLength) { await moverCursor(caminho.b, v); return; }
  const len = e.getTotalLength();
  e.style.strokeDasharray = `${len}`;
  e.style.strokeDashoffset = `${len}`;
  const dur = Math.min(1400, Math.max(400, len * 2)) * v;
  await animar(dur, (t) => {
    e.style.strokeDashoffset = `${len * (1 - t)}`;
    const q = e.getPointAtLength(len * t);
    colocarCursor({ x: q.x, y: q.y });
  });
  e.style.strokeDasharray = '';
  e.style.strokeDashoffset = '';
  if (alvo.tipo === 'link') e.removeAttribute('style');
}
function destacar(alvo) {
  if (!alvo || !alvo.id) return;
  const e = conteudo.querySelector(`[data-id="${alvo.id}"]`);
  if (e) e.classList.add('destaque-acao');
}

function visivel(f) {
  if (!f || f.vista === 'atual') return true;
  return f.vista === vista.tipo && (f.vista === 'mapa' || f.dispositivo === vista.dispositivo);
}

async function animarAgente(ev) {
  const v = velocidade();
  const antigo = estado;
  const f = ev.foco || { vista: 'atual', alvo: { tipo: 'nenhum' } };
  statusAgente('Agente: ' + ev.mensagem, true);
  if (v === 0) { aplicarEstado(ev.estado); registrar(ev); statusAgente('Agente: pronto', false); return; }
  if ($('#seguir').checked && f.vista !== 'atual' && !visivel(f)) {
    vista = { tipo: f.vista, dispositivo: f.dispositivo || null };
    renderizar();
    await esperar(300 * v);
  }
  if (!visivel(f)) { aplicarEstado(ev.estado); registrar(ev); statusAgente('Agente: pronto', false); return; }
  if (f.alvo.tipo === 'controle') {
    // botão da barra de execução ou campo da serial: cursor HTML (fora do SVG)
    aplicarEstado(ev.estado);
    await animarControle(f.alvo.id, v);
    registrar(ev);
    statusAgente('Agente: pronto', false);
    return;
  }
  mostrar(cursor, true);
  if (ev.acao === 'dizer') {
    await falar(ev.mensagem, v);
  } else if (f.alvo.tipo === 'fio' || f.alvo.tipo === 'link') {
    const novo = extremos(f.alvo, ev.estado);
    const caminho = novo || extremos(f.alvo, antigo);
    if (caminho) {
      await moverCursor(caminho.a, v);
      await clicar(v);
      aplicarEstado(ev.estado);
      if (novo) await desenharTracado(f.alvo, caminho, v); else await moverCursor(caminho.b, v);
      await clicar(v);
    } else aplicarEstado(ev.estado);
  } else {
    const p = posAlvo(f.alvo, ev.estado) || posAlvo(f.alvo, antigo);
    if (p) { await moverCursor(p, v); await clicar(v); }
    aplicarEstado(ev.estado);
    destacar(f.alvo);
    await esperar(220 * v);
  }
  registrar(ev);
  statusAgente('Agente: pronto', false);
}

async function processar() {
  if (processando) return;
  processando = true;
  while (fila.length) {
    const ev = fila.shift();
    if (typeof aoEvento === 'function') aoEvento(ev);
    try {
      if (ev.ator === 'agente') await animarAgente(ev);
      else { aplicarEstado(ev.estado); registrar(ev); }
    } catch (e) {
      console.error(e);
      aplicarEstado(ev.estado);
    }
    if (ev.ator === 'agente') enviar({ tipo: 'ack', seq: ev.seq });
  }
  processando = false;
}

function aplicarEstado(est) {
  if (!est) return;
  if (est.execucao && typeof receberTodasExecucoes === 'function') {
    const ex = est.execucao;
    est = { ...est };
    delete est.execucao;
    estado = est;
    receberTodasExecucoes(ex, true);
  }
  estado = est;
  renderizar();
  if (window.simulacao) window.simulacao.estadoRede(est.rede); // simulacao.js
}

// ---------------------------------------------------------------- conexão
function enviar(obj) {
  if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj));
}
// Comando do usuário por HTTP: o erro volta na resposta. A mudança chega como evento pelo
// WebSocket; sem WebSocket (navegador de teste), o estado é buscado logo em seguida.
function comando(c) {
  fetch('/api/comando', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ator: 'usuario', comando: c }) })
    .then((r) => r.json())
    .then(async (r) => {
      if (!r.ok) { toast(r.erro); return; }
      if (!recebeuWs) aplicarEstado(await (await fetch('/api/estado')).json());
    })
    .catch((e) => toast('Não consegui falar com o app: ' + e));
}
function conectar() {
  ws = new WebSocket(`ws://${location.host}/ws`);
  ws.onopen = () => $('#conexao').classList.add('on');
  ws.onclose = () => { $('#conexao').classList.remove('on'); setTimeout(conectar, 1000); };
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    receberMensagem(d);
  };
}
// Trata uma mensagem do servidor (também usada pelo roteiro de teste, que injeta as mensagens).
function receberMensagem(d) {
  recebeuWs = true;
  if (d.tipo === 'estado') aplicarEstado(d.estado);
  else if (d.tipo === 'evento') { fila.push(d); processar(); }
  else if (d.tipo === 'execucao') { if (typeof receberExecucao === 'function') receberExecucao(d.dispositivo, d.execucao); }
  else if (d.tipo === 'erro') toast(d.mensagem);
  else if (d.tipo === 'rede' && window.simulacao) window.simulacao.receber(d); // simulacao.js
}
window.receberMensagem = receberMensagem;
// Sem mensagens pelo WebSocket (ex.: navegador headless de teste), busca o estado por HTTP: a cada
// 0,5 s com firmware rodando, senão a cada 1,5 s. Só redesenha se o laboratório mudou.
let ultimoPedido = 0;
let ultimoLab = '';
setInterval(async () => {
  if (recebeuWs) return;
  const rodando = typeof algumaExecucaoRodando === 'function' && algumaExecucaoRodando();
  if (!rodando && performance.now() - ultimoPedido < 1500) return;
  ultimoPedido = performance.now();
  try {
    const est = await (await fetch('/api/estado')).json();
    const execucao = est.execucao;
    delete est.execucao;
    const chave = JSON.stringify(est);
    if (chave !== ultimoLab) { ultimoLab = chave; aplicarEstado(est); }
    if (execucao && typeof receberTodasExecucoes === 'function') receberTodasExecucoes(execucao);
  } catch (_) { /* app fechado */ }
}, 500);

// ---------------------------------------------------------------- interação do usuário
function pontoSvg(ev) {
  return telaParaSvg({ x: ev.clientX, y: ev.clientY });
}

let arraste = null;
tela.addEventListener('pointerdown', (ev) => {
  const alvoPonto = ev.target.closest('[data-ponto]');
  if (alvoPonto) return; // clique em pino/furo é tratado no click
  const g = ev.target.closest('[data-tipo]');
  if (!g) { selecionado = null; linkPendente = null; renderizar(); return; }
  const tipo = g.getAttribute('data-tipo'), id = g.getAttribute('data-id');
  if (tipo === 'dispositivo' && ev.shiftKey) {
    if (linkPendente && linkPendente !== id) { comando({ acao: 'rede_conectar', a: linkPendente, b: id }); linkPendente = null; } else linkPendente = id;
    renderizar();
    return;
  }
  selecionado = { tipo, id };
  if (tipo === 'peca' && typeof pressionarPeca === 'function' && pressionarPeca(id, true)) {
    // botão com o firmware rodando: aperta em vez de arrastar
    const soltar = () => { pressionarPeca(id, false); window.removeEventListener('pointerup', soltar); };
    window.addEventListener('pointerup', soltar);
    renderizarSelecao();
    return;
  }
  if ((tipo === 'dispositivo' || (tipo === 'peca' && !g.getAttribute('data-encaixada')))) {
    const obj = tipo === 'dispositivo' ? estado.dispositivos.find((d) => d.id === id) : estado.pecas.find((p) => p.id === id);
    const p = pontoSvg(ev);
    arraste = { tipo, id, g, inicio: p, origem: { x: obj.x, y: obj.y }, movido: false };
    tela.setPointerCapture(ev.pointerId);
  }
  renderizarSelecao();
});
tela.addEventListener('pointermove', (ev) => {
  if (!arraste) return;
  const p = pontoSvg(ev);
  const dx = p.x - arraste.inicio.x, dy = p.y - arraste.inicio.y;
  if (Math.hypot(dx, dy) > 3) arraste.movido = true;
  const alvo = conteudo.querySelector(`[data-id="${arraste.id}"]`);
  if (alvo) alvo.setAttribute('transform', arraste.tipo === 'dispositivo' ? `translate(${arraste.origem.x + dx} ${arraste.origem.y + dy})` : `translate(${dx} ${dy})`);
});
tela.addEventListener('pointerup', (ev) => {
  if (!arraste) return;
  const a = arraste;
  arraste = null;
  if (!a.movido) { renderizar(); return; }
  const p = pontoSvg(ev);
  const x = Math.round(a.origem.x + p.x - a.inicio.x), y = Math.round(a.origem.y + p.y - a.inicio.y);
  comando({ acao: a.tipo === 'dispositivo' ? 'dispositivo_editar' : 'peca_editar', id: a.id, x, y });
});
tela.addEventListener('click', (ev) => {
  const alvo = ev.target.closest('[data-ponto]');
  if (!alvo || vista.tipo !== 'bancada') return;
  const ponto = alvo.getAttribute('data-ponto');
  if (!fioPendente) fioPendente = ponto;
  else if (fioPendente === ponto) fioPendente = null;
  else { comando({ acao: 'fio_ligar', dispositivo: vista.dispositivo, de: fioPendente, para: ponto }); fioPendente = null; }
  renderizar();
});
tela.addEventListener('dblclick', (ev) => {
  const g = ev.target.closest('[data-tipo="dispositivo"]');
  if (!g) return;
  const d = estado.dispositivos.find((x) => x.id === g.getAttribute('data-id'));
  if (d && (tipoDisp(d.tipo) || {}).bancada) { vista = { tipo: 'bancada', dispositivo: d.id }; renderizar(); }
});
function renderizarSelecao() {
  conteudo.querySelectorAll('.selecionado').forEach((e) => e.classList.remove('selecionado'));
  if (typeof aoSelecionar === 'function') aoSelecionar();
  if (!selecionado) return;
  const e = conteudo.querySelector(`[data-id="${selecionado.id}"]`);
  if (e) e.classList.add('selecionado');
}
document.addEventListener('keydown', (ev) => {
  if (ev.target.tagName === 'INPUT' || ev.target.tagName === 'SELECT' || ev.target.tagName === 'TEXTAREA') return;
  if (!$('#dialogo').classList.contains('oculto')) return;
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === 'z') { comando({ acao: 'desfazer' }); ev.preventDefault(); return; }
  if (ev.key === 'Escape') { fioPendente = null; linkPendente = null; selecionado = null; renderizar(); return; }
  if ((ev.key === 'Delete' || ev.key === 'Backspace') && selecionado) {
    const acoes = { peca: 'peca_remover', fio: 'fio_remover', dispositivo: 'dispositivo_remover', link: 'rede_desconectar' };
    comando({ acao: acoes[selecionado.tipo], id: selecionado.id });
    selecionado = null;
  }
});
$('#btn-mapa').onclick = () => { vista = { tipo: 'mapa', dispositivo: null }; renderizar(); };
$('#sel-bancada').onchange = (ev) => { if (ev.target.value) { vista = { tipo: 'bancada', dispositivo: ev.target.value }; renderizar(); } };
$('#nome-lab').onclick = () => { const n = prompt('Nome do laboratório', estado.nome); if (n) comando({ acao: 'laboratorio_renomear', nome: n }); };

// ---------------------------------------------------------------- início
// Link direto: #bancada/esp32-1 ou #mapa
function vistaDoEndereco() {
  const m = /^#bancada\/(.+)$/.exec(location.hash);
  if (m) vista = { tipo: 'bancada', dispositivo: decodeURIComponent(m[1]) };
  else if (location.hash === '#mapa') vista = { tipo: 'mapa', dispositivo: null };
}
window.addEventListener('hashchange', () => { vistaDoEndereco(); renderizar(); });

// Começa depois que os três scripts (editor.js, app.js, execucao.js) carregaram.
window.addEventListener('DOMContentLoaded', async () => {
  vistaDoEndereco();
  colocarCursor(posCursor);
  mostrar(cursor, false);
  mostrar($('#balao'), false);
  try {
    catalogo = await (await fetch('/api/catalogo')).json();
    aplicarEstado(await (await fetch('/api/estado')).json());
  } catch (e) { toast('Não consegui falar com o app: ' + e); }
  conectar();
});

// ---------------------------------------------------------------- tema claro/escuro
// Sem escolha salva, segue o sistema. O botão ◐ alterna e guarda a escolha.
(function tema() {
  const raiz = document.documentElement;
  const sistema = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;
  const salvo = () => { try { return localStorage.getItem('emu-tema'); } catch (_) { return null; } };
  const aplicar = () => {
    const t = salvo() || (sistema && sistema.matches ? 'escuro' : 'claro');
    raiz.setAttribute('data-tema', t);
  };
  aplicar();
  if (sistema && sistema.addEventListener) sistema.addEventListener('change', aplicar);
  const b = document.getElementById('btn-tema');
  if (b) b.onclick = () => {
    const novo = raiz.getAttribute('data-tema') === 'escuro' ? 'claro' : 'escuro';
    try { localStorage.setItem('emu-tema', novo); } catch (_) { /* sem armazenamento */ }
    aplicar();
    if (!salvo()) raiz.setAttribute('data-tema', novo);
  };
})();
