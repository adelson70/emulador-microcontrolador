'use strict';
// Interface do laboratório: Mapa (dispositivos e rede) e Bancada (placa + protoboard + peças).
// Recebe o estado e os eventos ao vivo pelo WebSocket. Eventos do agente (MCP) são animados com o
// cursor do agente antes de aparecerem; ao terminar, a interface manda "ack" e o servidor libera
// a resposta da ferramenta. Ver docs/14.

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
// Visual de cada placa: texto do módulo, nome na serigrafia e cor da placa. A pinagem, o LED e o
// botão BOOT vêm do catálogo (laboratorio/src/catalogo.rs).
const VISUAL_PLACA = {
  'esp32-devkit-v1': { modulo: 'ESP32', nome: 'DevKit V1', cor: '#1C1C1C', classico: true },
  'esp32-s3-devkitc-1': { modulo: 'ESP32-S3', nome: 'S3-DevKitC-1', cor: '#1C1C1C' },
  'esp32-c3-devkitm-1': { modulo: 'ESP32-C3', nome: 'C3-DevKitM-1', cor: '#1C1C1C' },
  'esp32-c6-devkitc-1': { modulo: 'ESP32-C6', nome: 'C6-DevKitC-1', cor: '#1C1C1C' },
  'arduino-uno': { modulo: 'ATmega328P', nome: 'Arduino Uno', cor: '#00727A' },
  'raspberry-pi-pico': { modulo: 'RP2040', nome: 'Pico', cor: '#1E6B30' },
};

// Geometria da placa do dispositivo aberto na bancada: 27 px entre pinos até 16 por lado,
// 21 px acima disso (as DevKits do S3 têm 22).
function geometriaPlaca() {
  const d = estado && vista.tipo === 'bancada' && estado.dispositivos.find((x) => x.id === vista.dispositivo);
  const tipo = d ? d.tipo : 'esp32-devkit-v1';
  const info = catalogo && (catalogo.placas || []).find((x) => x.dispositivo === tipo);
  const esq = info ? info.pinos_esquerda : ESQ, dir = info ? info.pinos_direita : DIR;
  const n = Math.max(esq.length, dir.length);
  const passo = n <= 16 ? 27 : 21;
  return { x: 60, y: 110, w: 170, h: 48 + (n - 1) * passo + 44, esq, dir, passo, tipo, info, visual: VISUAL_PLACA[tipo] || { modulo: tipo, nome: '', cor: '#1C1C1C' } };
}
const PB = { x: 330, y: 190, w: 960, h: 380 };
const LINHAS = 'abcdefghij';

function posPinoPlaca(n, g = geometriaPlaca()) {
  let i = g.esq.indexOf(n);
  if (i >= 0) return { x: g.x + 16, y: g.y + 48 + i * g.passo };
  i = g.dir.indexOf(n);
  if (i >= 0) return { x: g.x + g.w - 16, y: g.y + 48 + i * g.passo };
  return null;
}
// O que está escrito na placa ao lado do pino.
function serigrafia(n, g = geometriaPlaca()) {
  if (g.visual.classico) {
    const especiais = { GPIO36: 'VP', GPIO39: 'VN', GPIO1: 'TX0', GPIO3: 'RX0', GPIO17: 'TX2', GPIO16: 'RX2', GND2: 'GND' };
    if (especiais[n]) return especiais[n];
    return n.startsWith('GPIO') ? 'D' + n.slice(4) : n;
  }
  const det = g.info && g.info.detalhes;
  if (det && det.uart0[0] === n) return 'TX';
  if (det && det.uart0[1] === n) return 'RX';
  const sem = n.replace(/_\d+$/, '').replace(/^(GND|NC)\d+$/, '$1');
  // DevKits novas da Espressif: só o número do GPIO.
  return det && sem.startsWith('GPIO') ? sem.slice(4) : sem;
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
  rele: { VCC: [-42, -12], GND: [-42, 0], IN: [-42, 12] },
  ldr: { 1: [-6, 26], 2: [6, 26] },
};
const OFFSET_ENCAIXE = { led: [0, -28], resistor: [0, 0], botao: [0, 0], 'led-rgb': [0, -30], ldr: [0, -26], buzzer: [0, -28], ssd1306: [0, 46], servo: [50, 0], rele: [44, 0] };

function geometriaPeca(p) {
  const locais = PINOS_LOCAIS[p.tipo] || {};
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

function posPonto(est, ponto) {
  const i = ponto.indexOf(':');
  const dono = ponto.slice(0, i), pino = ponto.slice(i + 1);
  if (dono === 'placa') return posPinoPlaca(pino);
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

  desenharPlaca();

  // peças
  for (const p of estado.pecas.filter((x) => x.dispositivo === id)) desenharPeca(p);

  // fios (por cima das peças, como jumpers de verdade)
  for (const f of estado.fios.filter((x) => x.dispositivo === id)) {
    const a = posPonto(estado, f.de), b = posPonto(estado, f.para);
    if (!a || !b) continue;
    const cor = COR_FIO[f.cor] || f.cor || '#E8B417';
    el('path', { d: caminhoFio(a, b), class: 'fio' + (sel('fio', f.id) ? ' selecionado' : ''), stroke: cor, 'data-id': f.id, 'data-tipo': 'fio' }, conteudo).appendChild(titulo(`${f.id}: ${f.de} → ${f.para}`));
    for (const q of [a, b]) el('rect', { x: q.x - 3, y: q.y - 7, width: 6, height: 9, class: 'ponta-fio', fill: cor }, conteudo);
  }
}

// Placa do dispositivo aberto: corpo, módulo, LED, botão BOOT, conector USB e pinos.
function desenharPlaca() {
  const g = geometriaPlaca(), v = g.visual, det = g.info && g.info.detalhes;
  const meio = g.x + g.w / 2;
  el('rect', { x: g.x, y: g.y, width: g.w, height: g.h, rx: 8, class: 'placa-corpo', fill: v.cor, 'data-placa': g.tipo }, conteudo);
  el('rect', { x: meio - 23, y: g.y + 14, width: 46, height: 120, rx: 3, class: 'placa-modulo' }, conteudo);
  el('text', { x: meio, y: g.y + 80, class: 'placa-texto', 'text-anchor': 'middle', fill: '#333', style: v.modulo.length > 6 ? 'font-size:8px' : null }, conteudo, v.modulo);
  // Nome da placa: deitado no meio (como na serigrafia) quando as colunas de pinos não deixam espaço.
  if (v.classico) el('text', { x: meio, y: g.y + g.h - 170, class: 'placa-texto', 'text-anchor': 'middle' }, conteudo, v.nome);
  else el('text', { x: meio + 3, y: g.y + g.h - 90, class: 'placa-texto', 'text-anchor': 'start', transform: `rotate(-90 ${meio + 3} ${g.y + g.h - 90})` }, conteudo, v.nome);
  if (det && det.led) {
    el('rect', { x: meio - 18, y: g.y + 150, width: 10, height: 10, rx: 2, class: 'placa-led', fill: det.led_rgb ? '#F2F2F2' : '#5BC0EB', stroke: '#888' }, conteudo)
      .appendChild(titulo(`LED${det.led_rgb ? ' RGB (WS2812)' : ''} da placa: ${det.led}`));
    el('text', { x: meio - 13, y: g.y + 172, class: 'placa-texto', 'text-anchor': 'middle', style: 'font-size:7px' }, conteudo, det.led_rgb ? 'RGB' : 'LED');
  }
  if (det && det.botao_boot) {
    el('rect', { x: meio + 6, y: g.y + 148, width: 14, height: 14, rx: 2, fill: '#C8C8C8', class: 'placa-botao' }, conteudo)
      .appendChild(titulo(`Botão BOOT: ${det.botao_boot} (em GND no boot = modo de gravação)`));
    el('circle', { cx: meio + 13, cy: g.y + 155, r: 4, fill: '#333' }, conteudo);
    el('text', { x: meio + 13, y: g.y + 172, class: 'placa-texto', 'text-anchor': 'middle', style: 'font-size:7px' }, conteudo, 'BOOT');
  }
  el('rect', { x: meio - 18, y: g.y + g.h - 18, width: 36, height: 22, rx: 3, fill: '#9AA0A6' }, conteudo);
  for (const [lista, esq] of [[g.esq, true], [g.dir, false]]) {
    for (const n of lista) {
      const p = posPinoPlaca(n, g);
      el('text', { x: esq ? p.x + 12 : p.x - 12, y: p.y + 3.5, class: 'placa-texto', 'text-anchor': esq ? 'start' : 'end' }, conteudo, serigrafia(n, g));
      el('circle', { cx: p.x, cy: p.y, r: g.passo < 27 ? 4.5 : 5, class: 'pino' + (fioPendente === 'placa:' + n ? ' marcado' : ''), 'data-ponto': 'placa:' + n }, conteudo).appendChild(titulo(n));
    }
  }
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
      corpo('circle', { r: 11, fill: COR_LED[pr.cor] || pr.cor || '#D0342C', stroke: '#00000033', 'stroke-width': 1 });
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
      el('circle', { cx: 12, r: 9, fill: '#FFFFFF' }, c);
      break;
    case 'rele':
      corpo('rect', { x: -30, y: -24, width: 60, height: 48, rx: 3, fill: '#1E5AA8' });
      el('rect', { x: -16, y: -14, width: 32, height: 28, fill: '#1C1C1C' }, c);
      break;
    case 'ldr':
      corpo('circle', { r: 9, fill: '#E8B417', stroke: '#A07C10' });
      el('path', { d: 'M-6 -2 L-3 2 L0 -2 L3 2 L6 -2', stroke: '#7B3F00', fill: 'none', 'stroke-width': 1.5 }, c);
      break;
    default:
      corpo('rect', { x: -20, y: -20, width: 40, height: 40, fill: '#999' });
  }
  for (const [n, q] of Object.entries(geo.pinos)) {
    const ponto = `${p.id}:${n}`;
    el('circle', { cx: q.x, cy: q.y, r: 3.5, class: 'pino' + (fioPendente === ponto ? ' marcado' : ''), 'data-ponto': ponto }, g).appendChild(titulo(ponto));
  }
  el('text', { x: geo.cx, y: geo.cy - (p.tipo === 'ssd1306' ? 44 : 30), class: 'rotulo-peca', 'text-anchor': 'middle' }, g, p.id);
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
    $('#dica-paleta').textContent = 'Arraste para mover. Shift+clique em dois dispositivos liga a rede. Duplo clique num ESP32 abre a bancada. Delete remove; Ctrl+Z desfaz.';
  } else {
    $('#titulo-paleta').textContent = 'Peças';
    for (const t of catalogo.pecas) {
      const b = document.createElement('button');
      b.textContent = t.nome;
      b.title = t.descricao;
      b.onclick = () => comando({ acao: 'peca_adicionar', dispositivo: vista.dispositivo, tipo: t.id });
      lista.appendChild(b);
    }
    $('#dica-paleta').textContent = 'Clique num pino ou furo e depois em outro para ligar um fio. Arraste peças soltas. Delete remove; Ctrl+Z desfaz.';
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

function posAlvo(alvo, est) {
  if (!est || !alvo) return null;
  if (alvo.tipo === 'dispositivo') { const d = est.dispositivos.find((x) => x.id === alvo.id); return d ? { x: d.x, y: d.y } : null; }
  if (alvo.tipo === 'peca') { const p = est.pecas.find((x) => x.id === alvo.id); if (!p) return null; const g = geometriaPeca(p); return { x: g.cx, y: g.cy }; }
  return null;
}
function extremos(alvo, est) {
  if (!est) return null;
  if (alvo.tipo === 'fio') {
    const f = est.fios.find((x) => x.id === alvo.id);
    if (!f) return null;
    const a = posPonto(est, f.de), b = posPonto(est, f.para);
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
  estado = est;
  renderizar();
}

// ---------------------------------------------------------------- conexão
function enviar(obj) {
  if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj));
}
function comando(c) {
  if (ws && ws.readyState === 1) enviar({ tipo: 'comando', comando: c });
  else fetch('/api/comando', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ator: 'usuario', comando: c }) })
    .then((r) => r.json()).then((r) => { if (!r.ok) toast(r.erro); return fetch('/api/estado'); }).then((r) => r.json()).then(aplicarEstado);
}
function conectar() {
  ws = new WebSocket(`ws://${location.host}/ws`);
  ws.onopen = () => $('#conexao').classList.add('on');
  ws.onclose = () => { $('#conexao').classList.remove('on'); setTimeout(conectar, 1000); };
  ws.onmessage = (m) => {
    recebeuWs = true;
    const d = JSON.parse(m.data);
    if (d.tipo === 'estado') aplicarEstado(d.estado);
    else if (d.tipo === 'evento') { fila.push(d); processar(); }
    else if (d.tipo === 'erro') toast(d.mensagem);
  };
}
// Sem mensagens pelo WebSocket (ex.: navegador headless de teste), busca o estado por HTTP.
setInterval(async () => {
  if (recebeuWs) return;
  try { aplicarEstado(await (await fetch('/api/estado')).json()); } catch (_) { /* app fechado */ }
}, 1500);

// ---------------------------------------------------------------- interação do usuário
function pontoSvg(ev) {
  const p = tela.createSVGPoint();
  p.x = ev.clientX;
  p.y = ev.clientY;
  return p.matrixTransform(tela.getScreenCTM().inverse());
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
  if (!selecionado) return;
  const e = conteudo.querySelector(`[data-id="${selecionado.id}"]`);
  if (e) e.classList.add('selecionado');
}
document.addEventListener('keydown', (ev) => {
  if (ev.target.tagName === 'INPUT' || ev.target.tagName === 'SELECT') return;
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

(async () => {
  vistaDoEndereco();
  colocarCursor(posCursor);
  mostrar(cursor, false);
  mostrar($('#balao'), false);
  try {
    catalogo = await (await fetch('/api/catalogo')).json();
    aplicarEstado(await (await fetch('/api/estado')).json());
  } catch (e) { toast('Não consegui falar com o app: ' + e); }
  conectar();
})();
