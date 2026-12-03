'use strict';
// Execução do firmware na interface: barra (firmware, compilar, executar, pausar, reiniciar,
// velocidade), monitor serial, plotter, aba Lógica, peças vivas (LED, display, servo…), editor,
// painel da peça, Importar/Exportar. Usa os mesmos comandos do agente (docs/14); as leituras vão por
// HTTP (`/api/comando`) porque precisam da resposta. A serial é lida com `serial_ler` + `desde`,
// que não mexe no cursor de leitura do agente.

const execs = {}; // dispositivo -> último estado da execução (mensagem `execucao`)
const serial = {}; // dispositivo -> { pos, texto, lendo, parcial }
const plot = {}; // dispositivo -> { series: Map(nome -> números) }
const traco = {}; // dispositivo -> [{ t, n: { pino: nível } }]
const MAX_SERIAL = 200000;
const MAX_PONTOS = 300;
const MAX_AMOSTRAS = 6000;
let editor = null;
let editorDisp = null;
let abaInferior = 'serial';
let abaLateral = 'atividade';

// ---------------------------------------------------------------- utilidades
async function pedir(c) {
  const r = await fetch('/api/comando', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ator: 'usuario', comando: c }),
  });
  const j = await r.json();
  if (!j.ok) throw new Error(j.erro || 'falhou');
  return j.resultado.dados;
}
function dispAtual() {
  return vista.tipo === 'bancada' ? vista.dispositivo : null;
}
function fmtTempo(s) {
  const m = Math.floor(s / 60);
  const resto = s - m * 60;
  return `${m}:${resto.toFixed(2).padStart(5, '0').replace('.', ',')}`;
}
function paraBase64(buf) {
  const b = new Uint8Array(buf);
  let s = '';
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode.apply(null, b.subarray(i, i + 0x8000));
  return btoa(s);
}
function deBase64(t) {
  const s = atob(t);
  const b = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i);
  return b;
}
function baixar(nome, texto, tipo = 'text/plain') {
  window.__ultimoDownload = { nome, texto };
  const url = URL.createObjectURL(new Blob([texto], { type: tipo }));
  const a = document.createElement('a');
  a.href = url;
  a.download = nome;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}
function aviso(msg) {
  const t = $('#toast');
  t.textContent = msg;
  t.classList.remove('oculto');
  t.classList.add('info');
  clearTimeout(toast.h);
  toast.h = setTimeout(() => { t.classList.add('oculto'); t.classList.remove('info'); }, 3500);
}
function erro(e) {
  $('#toast').classList.remove('info');
  toast(String(e && e.message ? e.message : e).slice(0, 400));
}
function algumaExecucaoRodando() {
  return Object.values(execs).some((e) => e.estado === 'rodando');
}

// ---------------------------------------------------------------- estado da execução
function receberExecucao(disp, e) {
  const antes = execs[disp];
  execs[disp] = e;
  const s = serial[disp];
  if (s && e.serial_bytes < s.pos) reiniciarSerial(disp);
  if (antes && e.tempo_s + 1e-9 < antes.tempo_s) { traco[disp] = []; }
  amostrar(disp, e);
  if (e.serial_bytes > ((serial[disp] && serial[disp].pos) || 0)) lerSerial(disp);
  if (disp === dispAtual()) {
    atualizarVivo();
    atualizarBarraExec();
    if (abaInferior === 'logica') desenharLogica();
    if (abaLateral === 'peca') atualizarPainelPeca(true);
  }
}
function receberTodasExecucoes(mapa, completo) {
  if (completo) for (const k of Object.keys(execs)) if (!(k in mapa)) delete execs[k];
  for (const [k, v] of Object.entries(mapa)) receberExecucao(k, v);
  if (completo) atualizarBarraExec();
}
function aoEvento(ev) {
  const d = ev.foco && ev.foco.dispositivo;
  if (d && (ev.acao === 'firmware_carregar' || ev.acao === 'compilar')) reiniciarSerial(d);
  // dispositivo removido: a execução dele acabou
  if (ev.estado) for (const k of Object.keys(execs)) if (!ev.estado.dispositivos.find((x) => x.id === k)) delete execs[k];
}

// ---------------------------------------------------------------- serial
function reiniciarSerial(disp) {
  serial[disp] = { pos: 0, texto: '', lendo: false, parcial: '' };
  for (const k of Object.keys(serialExtra)) if (k.startsWith(disp + ':')) delete serialExtra[k];
  plot[disp] = { series: new Map() };
  if (disp === dispAtual()) { mostrarSerial(); desenharPlotter(); }
}
async function lerSerial(disp) {
  const s = serial[disp] || (reiniciarSerial(disp), serial[disp]);
  if (s.lendo) return;
  s.lendo = true;
  try {
    for (let volta = 0; volta < 20; volta++) {
      const d = await pedir({ acao: 'serial_ler', dispositivo: disp, desde: s.pos });
      if (serial[disp] !== s) return; // reiniciada no meio
      if (d.texto) {
        s.texto += d.texto.replace(/\r/g, '');
        if (s.texto.length > MAX_SERIAL) s.texto = s.texto.slice(-MAX_SERIAL);
        alimentarPlotter(disp, d.texto);
      }
      s.pos = d.fim;
      const e = execs[disp];
      if (!e || e.serial_bytes <= s.pos) break;
    }
  } catch (_) { /* sessão encerrada */ } finally { s.lendo = false; }
  if (disp === dispAtual()) { mostrarSerial(); if (abaInferior === 'plotter') desenharPlotter(); }
}
// UART1–3 (Serial1/2/3): lidas com `serial_ler` + `porta` + `desde` enquanto a porta está
// escolhida na aba Serial. A primeira leitura liga o registro no app (no ESP32 clássico isso
// desliga o salto do tempo ocioso, por isso não liga sozinha).
let portaSerial = 0;
const serialExtra = {};
const PORTAS_SERIAL = { 'arduino-uno': 1, 'arduino-mega': 4, 'esp32-c3-devkitm-1': 2, 'esp32-c6-devkitc-1': 2, 'raspberry-pi-pico': 2 };
let portasDe = null;
function atualizarPortasSerial(disp) {
  if (portasDe === disp) return;
  portasDe = disp;
  const sel = $('#serial-porta');
  const n = disp ? PORTAS_SERIAL[tipoDoDispositivo(disp)] || 3 : 1;
  sel.textContent = '';
  for (let i = 0; i < n; i++) { const o = document.createElement('option'); o.value = i; o.textContent = `UART${i}`; sel.appendChild(o); }
  portaSerial = 0;
  sel.value = '0';
  sel.disabled = n < 2;
}
async function lerUartExtra(disp, porta) {
  const k = `${disp}:${porta}`;
  const s = serialExtra[k] || (serialExtra[k] = { pos: 0, texto: '', lendo: false, erro: '' });
  if (s.lendo) return;
  s.lendo = true;
  try {
    const d = await pedir({ acao: 'serial_ler', dispositivo: disp, porta, desde: s.pos });
    if (d.texto) {
      s.texto += d.texto.replace(/\r/g, '');
      if (s.texto.length > MAX_SERIAL) s.texto = s.texto.slice(-MAX_SERIAL);
    }
    s.pos = d.fim;
    s.erro = '';
  } catch (e) { s.erro = String(e && e.message ? e.message : e); } finally { s.lendo = false; }
  if (disp === dispAtual() && portaSerial === porta) mostrarSerial();
}
setInterval(() => {
  const d = dispAtual();
  if (d && portaSerial && execs[d] && abaInferior === 'serial') lerUartExtra(d, portaSerial);
}, 500);
function mostrarSerial() {
  const disp = dispAtual();
  atualizarPortasSerial(disp);
  const pre = $('#serial-saida');
  const ex = disp && portaSerial ? serialExtra[`${disp}:${portaSerial}`] : null;
  const t = portaSerial
    ? (ex ? ex.texto || (ex.erro ? `(${ex.erro})` : '') : '')
    : disp && serial[disp] ? serial[disp].texto : '';
  if (pre.textContent !== t) pre.textContent = t;
  if ($('#serial-rolar').checked) pre.scrollTop = pre.scrollHeight;
}
async function enviarSerial() {
  const disp = dispAtual();
  const campo = $('#serial-entrada');
  if (!disp || !execs[disp]) { erro('carregue um firmware antes de usar a serial'); return; }
  const fim = { lf: '\n', crlf: '\r\n' }[$('#serial-fim').value] || '';
  try {
    await pedir({ acao: 'serial_escrever', dispositivo: disp, texto: campo.value + fim, porta: portaSerial });
    campo.value = '';
  } catch (e) { erro(e); }
}

// ---------------------------------------------------------------- plotter
// Formato do Arduino IDE: números separados por espaço, vírgula ou tab, com rótulo opcional
// (`temp:24.5 umid:60`). Cada linha completa vira um ponto de cada série.
function alimentarPlotter(disp, texto) {
  const s = serial[disp];
  const p = plot[disp] || (plot[disp] = { series: new Map() });
  const partes = (s.parcial + texto).split('\n');
  s.parcial = partes.pop();
  if (s.parcial.length > 4096) s.parcial = '';
  for (const linha of partes) {
    const toks = linha.trim().split(/[\s,;]+/).filter(Boolean);
    if (!toks.length) continue;
    const valores = [];
    let ok = true;
    toks.forEach((tk, i) => {
      const m = /^(?:([^:]+):)?(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)$/.exec(tk);
      if (!m) { ok = false; return; }
      valores.push([m[1] || `valor ${i + 1}`, parseFloat(m[2])]);
    });
    if (!ok) continue;
    for (const [nome, v] of valores) {
      if (!p.series.has(nome)) p.series.set(nome, []);
      const arr = p.series.get(nome);
      arr.push(v);
      if (arr.length > MAX_PONTOS) arr.shift();
    }
  }
}
const CORES_SERIE = ['#E86A17', '#2B5BB8', '#2E9E5B', '#C62828', '#7B4FB0', '#B7791F'];
function tamanhoSvg(svg, padrao) {
  const r = svg.getBoundingClientRect();
  const w = Math.max(200, Math.round(r.width || padrao.w));
  const h = Math.max(80, Math.round(r.height || padrao.h));
  svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
  return { w, h };
}
function desenharPlotter() {
  const svg = $('#plotter');
  svg.textContent = '';
  const leg = $('#plotter-legenda');
  leg.textContent = '';
  const disp = dispAtual();
  const p = disp && plot[disp];
  const { w, h } = tamanhoSvg(svg, { w: 900, h: 160 });
  el('rect', { x: 0, y: 0, width: w, height: h, class: 'grafico-fundo' }, svg);
  if (!p || !p.series.size) {
    el('text', { x: 16, y: 28, class: 'grafico-vazio' }, svg, 'Sem números na serial ainda. Ex.: Serial.print("temp:"); Serial.println(t);');
    return;
  }
  let min = Infinity, max = -Infinity;
  for (const arr of p.series.values()) for (const v of arr) { if (v < min) min = v; if (v > max) max = v; }
  if (min === max) { min -= 1; max += 1; }
  const m = 6, ax = 52;
  const y = (v) => m + (h - 2 * m) * (1 - (v - min) / (max - min));
  for (const v of [min, (min + max) / 2, max]) {
    el('line', { x1: ax, y1: y(v), x2: w, y2: y(v), class: 'grafico-grade' }, svg);
    el('text', { x: ax - 6, y: y(v) + 4, class: 'grafico-eixo', 'text-anchor': 'end' }, svg, Number(v.toPrecision(4)));
  }
  let i = 0;
  // com poucos pontos o gráfico ocupa a largura toda; depois anda para a esquerda
  const maior = Math.max(...[...p.series.values()].map((a) => a.length));
  const passo = (w - ax - m) / Math.max(1, maior - 1);
  for (const [nome, arr] of p.series) {
    const cor = CORES_SERIE[i++ % CORES_SERIE.length];
    const x0 = w - m - (arr.length - 1) * passo;
    const pts = arr.map((v, k) => `${(x0 + k * passo).toFixed(1)},${y(v).toFixed(1)}`).join(' ');
    el('polyline', { points: pts, fill: 'none', stroke: cor, 'stroke-width': 2 }, svg);
    const item = document.createElement('span');
    item.innerHTML = `<i style="background:${cor}"></i>`;
    item.appendChild(document.createTextNode(`${nome}: ${arr[arr.length - 1]}`));
    leg.appendChild(item);
  }
}

// ---------------------------------------------------------------- lógica (traço dos pinos)
function amostrar(disp, e) {
  const lista = traco[disp] || (traco[disp] = []);
  const n = {};
  for (const [pino, v] of Object.entries(e.pinos || {})) n[pino] = v.nivel === 0 || v.nivel === 1 ? v.nivel : null;
  const ultimo = lista[lista.length - 1];
  if (ultimo && Math.abs(ultimo.t - e.tempo_s) < 1e-9) ultimo.n = n;
  else lista.push({ t: e.tempo_s, n });
  if (lista.length > MAX_AMOSTRAS) lista.splice(0, lista.length - MAX_AMOSTRAS);
}
function pinosDoTraco(lista) {
  const nomes = new Set();
  for (const a of lista) for (const [k, v] of Object.entries(a.n)) if (v !== null) nomes.add(k);
  return [...nomes].sort((a, b) => a.localeCompare(b, 'pt-BR', { numeric: true }));
}
function desenharLogica() {
  const svg = $('#logica');
  svg.textContent = '';
  const disp = dispAtual();
  const lista = (disp && traco[disp]) || [];
  const pinos = pinosDoTraco(lista);
  const { w, h } = tamanhoSvg(svg, { w: 900, h: 140 });
  el('rect', { x: 0, y: 0, width: w, height: h, class: 'grafico-fundo' }, svg);
  if (!lista.length || !pinos.length) {
    el('text', { x: 16, y: 28, class: 'grafico-vazio' }, svg, 'Sem traço: ligue um pino da placa a uma peça e execute o firmware.');
    return;
  }
  const janela = parseFloat($('#logica-janela').value);
  const tFim = lista[lista.length - 1].t;
  const tIni = Math.max(0, tFim - janela);
  const ax = 70, base = 18;
  const alt = Math.max(14, Math.min(28, (h - base - 6) / pinos.length));
  const x = (t) => ax + (w - ax - 8) * ((t - tIni) / Math.max(janela, 1e-6));
  // eixo do tempo
  for (let k = 0; k <= 4; k++) {
    const t = tIni + (janela * k) / 4;
    el('line', { x1: x(t), y1: 0, x2: x(t), y2: h - base, class: 'grafico-grade' }, svg);
    el('text', { x: x(t), y: h - 4, class: 'grafico-eixo', 'text-anchor': 'middle' }, svg, `${t.toFixed(2).replace('.', ',')} s`);
  }
  pinos.forEach((pino, i) => {
    const y0 = 4 + i * alt, alto = y0 + 3, baixo = y0 + alt - 5;
    el('text', { x: 6, y: y0 + alt / 2 + 3, class: 'grafico-eixo' }, svg, pino);
    let d = '';
    let anterior = null;
    for (const a of lista) {
      if (a.t < tIni - 1e-9) { anterior = a.n[pino]; continue; }
      const v = a.n[pino];
      const yy = v === 1 ? alto : v === 0 ? baixo : (alto + baixo) / 2;
      if (!d) {
        const yi = anterior === 1 ? alto : anterior === 0 ? baixo : yy;
        d = `M${x(Math.max(tIni, a.t)).toFixed(1)} ${yi}`;
      }
      d += ` H${x(a.t).toFixed(1)} V${yy}`;
    }
    d += ` H${x(tFim).toFixed(1)}`;
    el('path', { d, class: 'traco', 'data-pino': pino }, svg);
  });
}
function exportarVcd() {
  const disp = dispAtual();
  const lista = (disp && traco[disp]) || [];
  const pinos = pinosDoTraco(lista);
  if (!pinos.length) { erro('não há traço para exportar'); return; }
  const ids = pinos.map((_, i) => String.fromCharCode(33 + i));
  let t = `$date ${new Date().toISOString()} $end\n$version emulador-mcu $end\n$timescale 1us $end\n$scope module ${disp.replace(/[^\w]/g, '_')} $end\n`;
  pinos.forEach((p, i) => { t += `$var wire 1 ${ids[i]} ${p.replace(/[^\w]/g, '_')} $end\n`; });
  t += '$upscope $end\n$enddefinitions $end\n';
  const atual = {};
  for (const a of lista) {
    let bloco = '';
    pinos.forEach((p, i) => {
      const v = a.n[p] === 1 ? '1' : a.n[p] === 0 ? '0' : 'z';
      if (atual[p] !== v) { atual[p] = v; bloco += `${v}${ids[i]}\n`; }
    });
    if (bloco) t += `#${Math.round(a.t * 1e6)}\n${bloco}`;
  }
  baixar(`${disp}.vcd`, t);
}

// ---------------------------------------------------------------- peças vivas
function estadoPeca(p) {
  const e = execs[p.dispositivo];
  return e && e.pecas ? e.pecas[p.id] : null;
}
function desenharVivo(p, g) {
  const st = estadoPeca(p);
  const pr = p.propriedades || {};
  switch (p.tipo) {
    case 'led': {
      if (!st || !st.aceso) return;
      const cor = COR_LED[pr.cor] || pr.cor || '#D0342C';
      const b = Math.max(0.15, Math.min(1, st.brilho ?? 1));
      el('circle', { r: 17, fill: cor, opacity: (0.12 + 0.22 * b).toFixed(2) }, g);
      el('circle', { r: 11, fill: cor, opacity: (0.45 + 0.55 * b).toFixed(2), class: 'led-aceso' }, g);
      for (let k = 0; k < 6; k++) {
        const a = (k * Math.PI) / 3;
        el('line', { x1: 20 * Math.cos(a), y1: 20 * Math.sin(a) - 2, x2: (20 + 6 * b) * Math.cos(a), y2: (20 + 6 * b) * Math.sin(a) - 2, stroke: cor, 'stroke-width': 2, opacity: b.toFixed(2) }, g);
      }
      return;
    }
    case 'led-rgb': {
      if (!st || !st.aceso) return;
      const c = (v) => Math.round(255 * Math.max(0, Math.min(1, v || 0)));
      el('circle', { r: 12, fill: `rgb(${c(st.r)},${c(st.g)},${c(st.b)})`, class: 'led-aceso' }, g);
      return;
    }
    case 'botao':
      if (st && st.fechado) el('circle', { r: 7, fill: '#E86A17' }, g);
      return;
    case 'ssd1306': {
      if (!st) return;
      el('rect', { x: -42, y: -24, width: 84, height: 44, fill: '#0A0A0A' }, g);
      if (!st.energizada || !st.bits_base64) return;
      const larg = st.largura || 128, alt = st.altura || 64;
      const bits = deBase64(st.bits_base64);
      const px = 84 / larg;
      const linhaBytes = larg / 8;
      let d = '';
      for (let y = 0; y < alt; y++) {
        let x = 0;
        while (x < larg) {
          const aceso = (bits[y * linhaBytes + (x >> 3)] >> (7 - (x & 7))) & 1;
          if (!aceso) { x++; continue; }
          const ini = x;
          while (x < larg && ((bits[y * linhaBytes + (x >> 3)] >> (7 - (x & 7))) & 1)) x++;
          d += `M${(-42 + ini * px).toFixed(3)} ${(-23 + y * px).toFixed(3)}h${((x - ini) * px).toFixed(3)}v${px.toFixed(3)}h${(-(x - ini) * px).toFixed(3)}z`;
        }
      }
      if (d) el('path', { d, fill: '#8FD3FF', class: 'pixels' }, g);
      return;
    }
    case 'lcd1602-i2c':
    case 'lcd2004-i2c': {
      if (!st) return;
      const grande = p.tipo === 'lcd2004-i2c';
      const w = grande ? 216 : 176, hh = grande ? 92 : 62;
      const cols = grande ? 20 : 16, rows = grande ? 4 : 2;
      el('rect', { x: -w / 2 + 10, y: -hh / 2 + 8, width: w - 20, height: hh - 16, rx: 2, fill: st.energizada ? '#9BC53D' : '#5E7A2A' }, g);
      if (!st.energizada) return;
      const linhas = Array.isArray(st.texto) ? st.texto : String(st.texto || '').split('\n');
      const ah = (hh - 16) / rows;
      for (let r = 0; r < rows; r++) {
        const t = (linhas[r] || '').padEnd(cols, ' ').slice(0, cols).replace(/ /g, '\u00a0');
        el('text', { x: -w / 2 + 14, y: -hh / 2 + 8 + ah * (r + 1) - ah * 0.25, class: 'lcd-texto', textLength: w - 28, lengthAdjust: 'spacingAndGlyphs', 'font-size': Math.min(16, ah * 0.8) }, g, t);
      }
      return;
    }
    case 'servo': {
      const ang = st && typeof st.angulo === 'number' ? st.angulo : 90;
      const h = el('g', { transform: `translate(12 0) rotate(${(ang - 90).toFixed(1)})`, class: 'servo-braco' }, g);
      el('rect', { x: -4, y: -28, width: 8, height: 32, rx: 4, fill: '#FFFFFF', stroke: '#BBBBBB' }, h);
      el('circle', { r: 7, fill: '#FFFFFF', stroke: '#BBBBBB' }, h);
      if (st) el('text', { x: -20, y: 30, class: 'valor-vivo' }, g, `${Math.round(ang)}°`);
      return;
    }
    case 'buzzer':
      if (st && st.tocando) {
        for (let k = 1; k <= 3; k++) el('path', { d: `M${16 + k * 5} -${6 + k * 3} Q${22 + k * 6} 0 ${16 + k * 5} ${6 + k * 3}`, fill: 'none', stroke: '#E86A17', 'stroke-width': 2 }, g);
        el('text', { x: 0, y: -22, class: 'valor-vivo', 'text-anchor': 'middle' }, g, `${Math.round(st.frequencia)} Hz`);
      }
      return;
    case 'rele':
      el('circle', { cx: -28, cy: -16, r: 3.5, fill: st && st.ligado ? '#FF5A4E' : '#5A1F1C' }, g);
      return;
    case 'neopixel': {
      if (!st || !Array.isArray(st.cores)) return;
      const n = Math.max(1, Math.min(16, Math.round(pr.pixels || 1)));
      const larg = Math.max(30, n * 18 + 6);
      st.cores.slice(0, n).forEach((c, k) => {
        if (!c || (c[0] | c[1] | c[2]) === 0) return;
        el('rect', { x: -larg / 2 + 5 + k * 18, y: -7, width: 14, height: 14, rx: 2, fill: `rgb(${c[0]},${c[1]},${c[2]})` }, g);
      });
      return;
    }
    case 'dht22': {
      const v = (st && st.propriedades) || pr;
      if (v.temperatura === undefined) return;
      el('text', { x: 0, y: 36, class: 'valor-vivo', 'text-anchor': 'middle' }, g, `${Number(v.temperatura).toFixed(1).replace('.', ',')} °C ${Math.round(v.umidade)} %`);
      return;
    }
    case 'display-7seg':
    case 'display-7seg-4': {
      if (!st || !st.bits_base64) return;
      const bits = deBase64(st.bits_base64);
      const nd = p.tipo === 'display-7seg' ? 1 : 4;
      for (let d = 0; d < nd; d++) if (bits[d]) desenharDigito7(g, (d - (nd - 1) / 2) * 30, 0, bits[d], 'none');
      return;
    }
    case 'motor-dc':
    case 'motor-passo-28byj48':
    case 'a4988':
    case 'encoder-ky040': {
      const ang = st && typeof st.angulo === 'number' ? st.angulo : 0;
      const raio = p.tipo === 'a4988' ? 14 : p.tipo === 'motor-passo-28byj48' ? 26 : 18;
      const cx = p.tipo === 'a4988' ? 40 : 0;
      el('circle', { cx, cy: 0, r: raio * 0.45, fill: '#EEEEEE', stroke: '#999' }, g);
      const h = el('g', { transform: `translate(${cx} 0) rotate(${ang.toFixed(1)})` }, g);
      el('rect', { x: -2, y: -raio, width: 4, height: raio, rx: 2, fill: '#E86A17' }, h);
      if (st) el('text', { x: cx, y: raio + 14, class: 'valor-vivo', 'text-anchor': 'middle' }, g, `${Math.round(ang)}°`);
      return;
    }
    case 'l298n':
    case 'teclado-4x4': {
      const linhas = st && (Array.isArray(st.texto) ? st.texto : st.texto ? [st.texto] : []);
      if (!linhas || !linhas.length) return;
      const topo = p.tipo === 'l298n' ? -6 : 62;
      linhas.forEach((t, k) => el('text', { x: 0, y: topo + k * 12, class: 'valor-vivo', 'text-anchor': 'middle', fill: p.tipo === 'l298n' ? '#fff' : null }, g, p.tipo === 'teclado-4x4' ? `tecla ${t}` : t));
      return;
    }
    case 'touch-esp32':
      if (st && st.ligado) el('circle', { r: 12, fill: '#E86A17', opacity: 0.6 }, g);
      return;
    case 'bme280':
    case 'ds18b20':
    case 'gps-neo6m': {
      const v = (st && st.propriedades) || pr;
      const fmt = (x, c = 1) => Number(x).toFixed(c).replace('.', ',');
      const t = p.tipo === 'bme280' ? `${fmt(v.temperatura)} °C ${fmt(v.pressao, 0)} hPa ${Math.round(v.umidade)} %`
        : p.tipo === 'ds18b20' ? `${fmt(v.temperatura)} °C`
          : `${fmt(v.latitude, 4)}, ${fmt(v.longitude, 4)}`;
      if (v.temperatura === undefined && v.latitude === undefined) return;
      el('text', { x: 0, y: (p.tipo === 'gps-neo6m' ? 27 : 20) + 14, class: 'valor-vivo', 'text-anchor': 'middle' }, g, t);
      return;
    }
    case 'hc-sr04': {
      const v = (st && st.propriedades) || pr;
      if (v.distancia_cm === undefined) return;
      el('text', { x: 0, y: 4, class: 'valor-vivo', 'text-anchor': 'middle', fill: '#fff' }, g, `${Math.round(v.distancia_cm)} cm`);
      return;
    }
    default:
  }
}
function desenharLedPlaca(g) {
  const disp = dispAtual();
  const e = disp && execs[disp];
  const pino = g.getAttribute('data-led');
  const tipo = tipoDoDispositivo(disp);
  const cor = desenhoPlaca(tipo).corLed;
  const nivel = e && e.pinos && e.pinos[pino] ? e.pinos[pino].nivel : null;
  if (nivel === 1) el('rect', { x: -9, y: -7, width: 18, height: 14, rx: 3, fill: cor, opacity: 0.35 }, g);
  el('rect', { x: -5, y: -3, width: 10, height: 6, rx: 1, fill: nivel === 1 ? cor : '#4A4A4A', class: nivel === 1 ? 'led-placa aceso' : 'led-placa' }, g);
}
function desenharRgbPlaca(g) {
  const disp = dispAtual();
  const e = disp && execs[disp];
  const cor = e && e.led_rgb_placa;
  if (!cor || cor === '#000000') return;
  el('rect', { x: -9, y: -9, width: 18, height: 18, rx: 4, fill: cor, opacity: 0.4 }, g);
  el('rect', { x: -5, y: -5, width: 10, height: 10, rx: 2, fill: cor, class: 'led-placa aceso' }, g)
    .appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'title')).textContent = `LED RGB da placa: ${cor}`;
}
function atualizarVivo() {
  const disp = dispAtual();
  if (!disp || !estado) return;
  conteudo.querySelectorAll('[data-vivo]').forEach((g) => {
    const id = g.getAttribute('data-vivo');
    g.textContent = '';
    if (id === 'placa') { desenharLedPlaca(g); return; }
    if (id === 'placa-rgb') { desenharRgbPlaca(g); return; }
    const p = estado.pecas.find((x) => x.id === id);
    if (p) desenharVivo(p, g);
  });
  // passar o mouse num pino mostra o nível atual
  const e = execs[disp];
  conteudo.querySelectorAll('[data-pino]').forEach((c) => {
    const n = c.getAttribute('data-pino');
    const v = e && e.pinos && e.pinos[n];
    const t = c.querySelector('title');
    if (t) t.textContent = v ? `${n}: nível ${v.nivel ?? '–'}, ${Number(v.tensao_v).toFixed(2).replace('.', ',')} V, ${v.modo}` : n;
    c.classList.toggle('alto', !!(v && v.nivel === 1));
  });
}

// ---------------------------------------------------------------- barra de execução
function atualizarBarraExec() {
  const disp = dispAtual();
  const temBancada = !!disp;
  $('#barra-exec').classList.toggle('oculto', !temBancada);
  $('#inferior').classList.toggle('oculto', !temBancada);
  if (!temBancada) return;
  const e = execs[disp];
  const est = $('#estado-exec');
  est.className = 'estado-exec' + (e ? ' ' + e.estado : '');
  est.textContent = e ? `${e.estado} · ${fmtTempo(e.tempo_s || 0)}` : 'sem firmware';
  est.title = e && e.parada ? `parou: ${e.parada}` : '';
  $('#firmware-exec').textContent = e ? `${e.firmware.nome} · ${e.chip}` : '';
  $('#btn-executar').disabled = !e || e.estado === 'rodando' || e.estado === 'parado';
  $('#btn-pausar').disabled = !e || e.estado !== 'rodando';
  $('#btn-reiniciar').disabled = !e;
}
async function acaoExec(acao) {
  const disp = dispAtual();
  if (!disp) return;
  try {
    const c = { acao, dispositivo: disp };
    if (acao === 'executar') c.velocidade = parseFloat($('#vel-exec').value);
    const d = await pedir(c);
    if (d && d.dispositivo) receberExecucao(disp, d);
  } catch (e) { erro(e); }
}
function aoMudarVelocidade() {
  const disp = dispAtual();
  if (disp && execs[disp] && execs[disp].estado === 'rodando') acaoExec('executar');
}

// ---------------------------------------------------------------- diálogo
function abrirDialogo(titulo, montar, aoOk) {
  const dlg = $('#dialogo');
  $('#dialogo-titulo').textContent = titulo;
  const corpo = $('#dialogo-corpo');
  corpo.textContent = '';
  montar(corpo);
  dlg.classList.remove('oculto');
  const ok = $('#dialogo-ok');
  const fechar = () => { dlg.classList.add('oculto'); ok.onclick = null; };
  $('#dialogo-cancelar').onclick = fechar;
  ok.disabled = false;
  ok.onclick = async () => {
    ok.disabled = true;
    try {
      if ((await aoOk(corpo)) !== false) fechar();
    } catch (e) { erro(e); } finally { ok.disabled = false; }
  };
  const primeiro = corpo.querySelector('input,select');
  if (primeiro) primeiro.focus();
}
function campo(corpo, rotulo, elemento) {
  const l = document.createElement('label');
  l.className = 'campo';
  const s = document.createElement('span');
  s.textContent = rotulo;
  l.appendChild(s);
  l.appendChild(elemento);
  corpo.appendChild(l);
  return elemento;
}
function criar(tag, attrs = {}) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}
function lerArquivo(arq, comoTexto) {
  return new Promise((ok, falha) => {
    const r = new FileReader();
    r.onload = () => ok(r.result);
    r.onerror = () => falha(r.error);
    if (comoTexto) r.readAsText(arq); else r.readAsArrayBuffer(arq);
  });
}

// Carregar firmware: arquivo escolhido (vai em base64) ou caminho no disco (arquivo ou pasta do build).
async function carregarFirmware(disp, origem) {
  const c = { acao: 'firmware_carregar', dispositivo: disp };
  if (origem.arquivo) {
    c.base64 = paraBase64(await lerArquivo(origem.arquivo, false));
    c.nome = origem.arquivo.name;
  } else if (origem.bytes) {
    c.base64 = paraBase64(origem.bytes);
    c.nome = origem.nome || 'firmware';
  } else c.caminho = origem.caminho;
  reiniciarSerial(disp);
  const d = await pedir(c);
  receberExecucao(disp, d);
  aviso(`Firmware ${d.firmware.nome} carregado em ${disp} (pausado)`);
  return d;
}
window.carregarFirmware = carregarFirmware;
function dialogoFirmware() {
  const disp = dispAtual();
  if (!disp) return;
  abrirDialogo(`Carregar firmware em ${disp}`, (corpo) => {
    campo(corpo, 'Arquivo (.hex, .bin, .elf, .uf2)', criar('input', { type: 'file', id: 'fw-arquivo', accept: '.hex,.bin,.elf,.uf2' }));
    campo(corpo, 'ou caminho no disco (arquivo ou pasta do build)', criar('input', { type: 'text', id: 'fw-caminho', class: 'mono', placeholder: 'C:\\projetos\\pisca\\build' }));
    const p = document.createElement('p');
    p.className = 'dica';
    p.textContent = 'ESP32: .bin inteiro, .elf ou a pasta com bootloader.bin + partitions.bin + app. O chip fica pausado: use Executar.';
    corpo.appendChild(p);
  }, async (corpo) => {
    const arq = corpo.querySelector('#fw-arquivo').files[0];
    const caminho = corpo.querySelector('#fw-caminho').value.trim();
    if (!arq && !caminho) { erro('escolha um arquivo ou informe o caminho'); return false; }
    await carregarFirmware(disp, arq ? { arquivo: arq } : { caminho });
  });
}

// ---------------------------------------------------------------- compilar
async function compilar() {
  const disp = dispAtual();
  if (!disp || !editor) return;
  salvarCodigo();
  const botoes = [$('#btn-compilar'), $('#codigo-compilar')];
  botoes.forEach((b) => { b.disabled = true; b.textContent = 'Compilando…'; });
  const saida = $('#compilacao-saida');
  saida.textContent = 'Compilando (na primeira vez o app baixa o arduino-cli e o núcleo da placa; pode levar minutos)…';
  mostrarAbaInferior('saida');
  reiniciarSerial(disp);
  try {
    const d = await pedir({ acao: 'compilar', dispositivo: disp, codigo: editor.valor() });
    let t = `Compilado para ${d.fqbn} (${d.nucleo}).\n`;
    if (d.uso) t += `Flash: ${d.uso.flash_usada} de ${d.uso.flash_total} bytes. RAM: ${d.uso.ram_usada} de ${d.uso.ram_total} bytes.\n`;
    if (d.dicas && d.dicas.length) t += '\nDicas:\n' + d.dicas.join('\n') + '\n';
    t += '\n' + (d.saida || '');
    saida.textContent = t;
    if (d.execucao) receberExecucao(disp, d.execucao);
    aviso('Compilado e carregado: use Executar');
  } catch (e) {
    saida.textContent = String(e.message || e);
    erro('a compilação falhou: veja a aba Compilação');
  } finally {
    botoes.forEach((b) => { b.disabled = false; b.textContent = 'Compilar'; });
  }
}

// ---------------------------------------------------------------- editor de código
const MODELOS = {
  'esp32-s3-devkitc-1': `// Pisca um LED externo no GPIO4 (ligue LED + resistor de 220 ohms até o GND) e conta na
// serial. O LED da placa é RGB (WS2812) e ainda não acende no emulador.
const int LED = 4;
int n = 0;

void setup() {
  Serial.begin(115200);
  pinMode(LED, OUTPUT);
  Serial.println("Ola do ESP32-S3!");
}

void loop() {
  digitalWrite(LED, HIGH);
  delay(500);
  digitalWrite(LED, LOW);
  delay(500);
  Serial.print("contador:");
  Serial.println(n++);
}
`,
  'esp32-c3-devkitm-1': `// Pisca um LED externo no GPIO4 (ligue LED + resistor de 220 ohms até o GND) e conta na
// serial. O LED da placa é RGB (WS2812) e ainda não acende no emulador.
const int LED = 4;
int n = 0;

void setup() {
  Serial.begin(115200);
  pinMode(LED, OUTPUT);
  Serial.println("Ola do ESP32-C3!");
}

void loop() {
  digitalWrite(LED, HIGH);
  delay(500);
  digitalWrite(LED, LOW);
  delay(500);
  Serial.print("contador:");
  Serial.println(n++);
}
`,
  'esp32-c6-devkitc-1': `// Pisca um LED externo no GPIO4 (ligue LED + resistor de 220 ohms até o GND) e conta na
// serial. O LED da placa é RGB (WS2812) e ainda não acende no emulador.
const int LED = 4;
int n = 0;

void setup() {
  Serial.begin(115200);
  pinMode(LED, OUTPUT);
  Serial.println("Ola do ESP32-C6!");
}

void loop() {
  digitalWrite(LED, HIGH);
  delay(500);
  digitalWrite(LED, LOW);
  delay(500);
  Serial.print("contador:");
  Serial.println(n++);
}
`,
  'esp32-devkit-v1': `// Pisca o LED ligado ao GPIO2 e conta na serial.
const int LED = 2;
int n = 0;

void setup() {
  Serial.begin(115200);
  pinMode(LED, OUTPUT);
  Serial.println("Ola do ESP32!");
}

void loop() {
  digitalWrite(LED, HIGH);
  delay(500);
  digitalWrite(LED, LOW);
  delay(500);
  Serial.print("contador:");
  Serial.println(n++);
}
`,
  'arduino-uno': `// Pisca o LED do D13 e manda números para o plotter.
const int LED = 13;
int n = 0;

void setup() {
  Serial.begin(9600);
  pinMode(LED, OUTPUT);
  Serial.println("Ola do Uno!");
}

void loop() {
  digitalWrite(LED, HIGH);
  delay(250);
  digitalWrite(LED, LOW);
  delay(250);
  Serial.print("onda:");
  Serial.print(sin(n * 0.3) * 100);
  Serial.print(" contador:");
  Serial.println(n++);
}
`,
  'arduino-mega': `// Pisca o LED do D13 (PB7) e escreve nas seriais 0 e 1 (D18 = TX1).
const int LED = 13;
int n = 0;

void setup() {
  Serial.begin(9600);
  Serial1.begin(9600);
  pinMode(LED, OUTPUT);
  Serial.println("Ola do Mega!");
}

void loop() {
  digitalWrite(LED, HIGH);
  delay(250);
  digitalWrite(LED, LOW);
  delay(250);
  Serial.print("contador:");
  Serial.println(n++);
  Serial1.println(analogRead(A15));
}
`,
  'raspberry-pi-pico': `// Pisca o LED da placa (GP25). No núcleo arduino-pico, Serial1 é a UART0 (GP0/GP1).
int n = 0;

void setup() {
  Serial1.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT);
  Serial1.println("Ola do Pico!");
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  delay(500);
  Serial1.print("contador:");
  Serial1.println(n++);
}
`,
};
function chaveCodigo(disp) {
  return `emu-codigo:${disp}`;
}
function codigoNoLab(disp) {
  const d = estado && estado.dispositivos.find((x) => x.id === disp);
  return d && typeof d.codigo === 'string' ? d.codigo : null;
}
// Guarda no navegador e, se mudou, no laboratório (`codigo_definir`: vai no arquivo salvo).
function salvarCodigo(noLab = true) {
  if (!editor || !editorDisp) return Promise.resolve();
  const disp = editorDisp, texto = editor.valor();
  try { localStorage.setItem(chaveCodigo(disp), texto); } catch (_) { /* sem armazenamento */ }
  if (!noLab || codigoNoLab(disp) === texto || !estado.dispositivos.some((x) => x.id === disp)) return Promise.resolve();
  return pedir({ acao: 'codigo_definir', dispositivo: disp, codigo: texto }).catch(erro);
}
function codigoDe(disp) {
  const doLab = codigoNoLab(disp);
  if (doLab !== null) return doLab;
  let t = null;
  try { t = localStorage.getItem(chaveCodigo(disp)); } catch (_) { t = null; }
  return t !== null ? t : MODELOS[tipoDoDispositivo(disp)] || MODELOS['esp32-devkit-v1'];
}
const ultimoDoLab = {};
function sincronizarEditor() {
  const disp = dispAtual();
  if (editor && disp && disp === editorDisp) {
    // o código mudou no laboratório por fora (agente, desfazer, arquivo aberto): mostra
    const l = codigoNoLab(disp);
    if (l !== null && l !== ultimoDoLab[disp]) {
      ultimoDoLab[disp] = l;
      if (editor.valor() !== l) editor.definir(l);
    }
    return;
  }
  if (!editor) return;
  salvarCodigo();
  editorDisp = disp;
  if (!disp) return;
  ultimoDoLab[disp] = codigoNoLab(disp);
  editor.definir(codigoDe(disp));
  $('#codigo-nome').textContent = `esboco_${disp.replace(/[^A-Za-z0-9]/g, '_')}.ino`;
  const tipo = tipoDoDispositivo(disp);
  $('#codigo-dica').textContent = {
    'esp32-devkit-v1': 'Compilar para ESP32 baixa o núcleo esp32 (mais de 300 MB) na primeira vez.',
    'arduino-uno': 'Compila com arduino:avr:uno. Ctrl+Enter compila e carrega; Ctrl+S guarda no laboratório.',
    'arduino-mega': 'Compila com arduino:avr:mega (ATmega2560). Ctrl+Enter compila e carrega.',
    'esp32-s3-devkitc-1': 'Compila com esp32:esp32:esp32s3 (núcleo esp32 baixado na primeira vez).',
    'esp32-c3-devkitm-1': 'Compila com esp32:esp32:esp32c3 (núcleo esp32 baixado na primeira vez).',
    'esp32-c6-devkitc-1': 'Compila com esp32:esp32:esp32c6 (núcleo esp32 baixado na primeira vez).',
    'raspberry-pi-pico': 'Compila com rp2040:rp2040:rpipico (núcleo baixado na primeira vez).',
  }[tipo] || '';
}

// ---------------------------------------------------------------- painel da peça
const FAIXA_PROP = {
  temperatura: [-40, 125, 0.1], umidade: [0, 100, 0.5], posicao: [0, 1, 0.01], distancia_cm: [0, 450, 1],
  lux: [0, 2000, 1], pressionado: [0, 1, 1], ax: [-4, 4, 0.01], ay: [-4, 4, 0.01], az: [-4, 4, 0.01],
  gx: [-500, 500, 1], gy: [-500, 500, 1], gz: [-500, 500, 1], pixels: [1, 16, 1], bounce_ms: [0, 50, 1],
  atraso_ms: [0, 100, 1], ativo_em_baixo: [0, 1, 1],
};
let pecaDoPainel = null;
function aoSelecionar() {
  if (selecionado && selecionado.tipo === 'peca') {
    mostrarAbaLateral('peca');
    atualizarPainelPeca(false);
  } else if (selecionado && selecionado.tipo === 'dispositivo' && dispositivoDeRede(selecionado.id)) {
    mostrarAbaLateral('peca');
  }
}
// Dispositivo do Mapa que tem painel de rede: os que recebem IP (falha) e o roteador (Wi-Fi).
function dispositivoDeRede(id) {
  const d = estado && estado.dispositivos.find((x) => x.id === id);
  if (!d) return null;
  const t = catalogo && catalogo.dispositivos.find((x) => x.id === d.tipo);
  return t && (t.recebe_ip || d.tipo === 'roteador-wifi') ? d : null;
}
// Painel de rede do dispositivo selecionado no Mapa: rede_falha (perda/latência/variação) e, no
// roteador, rede_wifi (SSID/senha). Os dois são comandos do laboratório (desfazer e arquivo).
let redeDoPainel = null;
function atualizarPainelRede(d) {
  const caixa = $('#peca-props');
  const chave = JSON.stringify([d.id, d.rede && d.rede.falha, d.rede && d.rede.wifi]);
  if (redeDoPainel === chave) return;
  redeDoPainel = chave;
  pecaDoPainel = null;
  caixa.textContent = '';
  const h = criar('h4');
  h.textContent = `${d.id} — rede`;
  caixa.appendChild(h);
  const linha = (rotulo, campo) => { const l = criar('div', { class: 'prop' }); const r = criar('label'); r.textContent = rotulo; l.appendChild(r); l.appendChild(campo); caixa.appendChild(l); return campo; };
  if (d.tipo === 'roteador-wifi') {
    const w = (d.rede && d.rede.wifi) || { ssid: 'laboratorio', senha: '' };
    const ssid = linha('SSID', criar('input', { type: 'text', class: 'mono larga', id: 'rede-ssid' }));
    ssid.value = w.ssid;
    const senha = linha('senha', criar('input', { type: 'text', class: 'mono larga', id: 'rede-senha', placeholder: 'vazia = aberta' }));
    senha.value = w.senha || '';
    const enviar = () => comando({ acao: 'rede_wifi', roteador: d.id, ssid: ssid.value, senha: senha.value });
    ssid.onchange = enviar;
    senha.onchange = enviar;
    const p = criar('p', { class: 'dica' });
    p.textContent = 'O firmware só conecta se o SSID e a senha do sketch baterem. Vale para o ESP32 que carregar ou reiniciar depois.';
    caixa.appendChild(p);
    return;
  }
  const f = (d.rede && d.rede.falha) || {};
  const campos = [['perda_pct', 'perda (%)', 100, 1], ['latencia_ms', 'latência (ms)', 2000, 10], ['variacao_ms', 'variação (ms)', 1000, 10]];
  for (const [k, rotulo, max, passo] of campos) {
    const num = linha(rotulo, criar('input', { type: 'number', class: 'num larga', min: 0, max, step: passo, id: `rede-${k}` }));
    num.value = f[k] || 0;
    num.onchange = () => comando({ acao: 'rede_falha', dispositivo: d.id, [k]: Math.max(0, parseFloat(num.value) || 0) });
  }
  const caida = linha('ligação caída', criar('input', { type: 'checkbox', id: 'rede-desligada' }));
  caida.checked = !!f.desligada;
  caida.onchange = () => comando({ acao: 'rede_falha', dispositivo: d.id, desligada: caida.checked });
  const p = criar('p', { class: 'dica' });
  p.textContent = 'Falha no que este dispositivo manda para a rede: pacotes perdidos aparecem como "(perdido)" nos eventos; com latência, chegam depois. Tudo zero tira a falha.';
  caixa.appendChild(p);
}
function atualizarPainelPeca(soVivo) {
  const caixa = $('#peca-props');
  const dRede = selecionado && selecionado.tipo === 'dispositivo' ? dispositivoDeRede(selecionado.id) : null;
  if (dRede) { atualizarPainelRede(dRede); return; }
  redeDoPainel = null;
  const id = selecionado && selecionado.tipo === 'peca' ? selecionado.id : null;
  const p = id && estado && estado.pecas.find((x) => x.id === id);
  if (!p) {
    pecaDoPainel = null;
    caixa.innerHTML = '<p class="dica">Selecione uma peça na bancada, ou um dispositivo de rede no Mapa.</p>';
    return;
  }
  const st = estadoPeca(p);
  if (soVivo && pecaDoPainel === p.id) {
    const v = caixa.querySelector('.peca-vivo');
    if (v) v.textContent = textoVivo(st);
    return;
  }
  pecaDoPainel = p.id;
  caixa.textContent = '';
  const tp = catalogo && catalogo.pecas.find((t) => t.id === p.tipo);
  const h = document.createElement('h4');
  h.textContent = `${p.id} — ${tp ? tp.nome : p.tipo}`;
  caixa.appendChild(h);
  if (tp && tp.descricao) { const d = document.createElement('p'); d.className = 'dica'; d.textContent = tp.descricao; caixa.appendChild(d); }
  const props = { ...((tp && tp.propriedades_padrao) || {}), ...(p.propriedades || {}), ...((st && st.propriedades) || {}) };
  if (p.tipo === 'botao') props.pressionado = st && st.fechado ? 1 : 0;
  for (const [k, v] of Object.entries(props)) {
    const linha = document.createElement('div');
    linha.className = 'prop';
    const r = document.createElement('label');
    r.textContent = k;
    linha.appendChild(r);
    if (typeof v === 'number') {
      const f = FAIXA_PROP[k];
      if (f) {
        const sl = criar('input', { type: 'range', min: f[0], max: f[1], step: f[2], 'data-prop': k });
        sl.value = v;
        const num = criar('input', { type: 'number', step: f[2], class: 'num' });
        num.value = v;
        sl.oninput = () => { num.value = sl.value; };
        sl.onchange = () => ajustarProp(p, k, parseFloat(sl.value));
        num.onchange = () => { sl.value = num.value; ajustarProp(p, k, parseFloat(num.value)); };
        linha.appendChild(sl);
        linha.appendChild(num);
      } else {
        const num = criar('input', { type: 'number', class: 'num larga', 'data-prop': k });
        num.value = v;
        num.onchange = () => ajustarProp(p, k, parseFloat(num.value));
        linha.appendChild(num);
      }
    } else if (k === 'cor' && p.tipo === 'led') {
      const s = document.createElement('select');
      for (const c of Object.keys(COR_LED)) { const o = document.createElement('option'); o.value = c; o.textContent = c; s.appendChild(o); }
      s.value = v;
      s.onchange = () => comando({ acao: 'peca_editar', id: p.id, propriedades: { cor: s.value } });
      linha.appendChild(s);
    } else {
      const t = criar('input', { type: 'text', class: 'mono larga' });
      t.value = v;
      t.onchange = () => comando({ acao: 'peca_editar', id: p.id, propriedades: { [k]: t.value } });
      linha.appendChild(t);
    }
    caixa.appendChild(linha);
  }
  if (p.tipo === 'botao') {
    const b = document.createElement('button');
    b.textContent = 'Segure para apertar';
    b.onpointerdown = () => pressionarPeca(p.id, true);
    b.onpointerup = b.onpointerleave = () => pressionarPeca(p.id, false);
    caixa.appendChild(b);
  }
  const v = document.createElement('pre');
  v.className = 'peca-vivo mono';
  v.textContent = textoVivo(st);
  caixa.appendChild(v);
}
function textoVivo(st) {
  if (!st) return 'Sem firmware rodando: a mudança edita a peça no laboratório.';
  const linhas = [];
  for (const [k, v] of Object.entries(st)) {
    if (k === 'bits_base64' || k === 'propriedades') continue;
    linhas.push(`${k}: ${typeof v === 'number' ? Number(v.toFixed(3)) : JSON.stringify(v)}`);
  }
  return linhas.join('\n') || '(sem estado)';
}
async function ajustarProp(p, k, valor) {
  if (!Number.isFinite(valor)) return;
  try {
    await pedir({ acao: 'peca_ajustar', peca: p.id, propriedade: k, valor });
  } catch (e) { erro(e); }
}
// Botão apertado com o mouse durante a execução. Devolve true se tratou (não arrasta).
function pressionarPeca(id, baixo) {
  const p = estado && estado.pecas.find((x) => x.id === id);
  if (!p || p.tipo !== 'botao' || !execs[p.dispositivo]) return false;
  if (pressionarPeca.ultimo === `${id}:${baixo}`) return true;
  pressionarPeca.ultimo = `${id}:${baixo}`;
  pedir({ acao: 'peca_ajustar', peca: id, propriedade: 'pressionado', valor: baixo ? 1 : 0 }).catch(erro);
  return true;
}

// ---------------------------------------------------------------- importar / exportar
function dialogoImportar() {
  abrirDialogo('Importar projeto', (corpo) => {
    campo(corpo, 'Arquivo (diagram.json, .fz, .sim1, .ino, platformio.ini)', criar('input', { type: 'file', id: 'imp-arquivo', accept: '.json,.fz,.sim1,.simu,.ino,.ini' }));
    campo(corpo, 'ou caminho no disco (arquivo, pasta ou .fzz)', criar('input', { type: 'text', id: 'imp-caminho', class: 'mono' }));
    const s = campo(corpo, 'Formato', criar('select', { id: 'imp-formato' }));
    for (const f of ['auto', 'wokwi', 'fritzing', 'simulide', 'arduino', 'platformio']) { const o = document.createElement('option'); o.value = f; o.textContent = f; s.appendChild(o); }
    const p = document.createElement('p');
    p.className = 'dica';
    p.textContent = 'Adiciona um microcontrolador novo (a placa do projeto) com a bancada importada; o que já existe fica. Ctrl+Z desfaz.';
    corpo.appendChild(p);
  }, async (corpo) => {
    const arq = corpo.querySelector('#imp-arquivo').files[0];
    const caminho = corpo.querySelector('#imp-caminho').value.trim();
    let formato = corpo.querySelector('#imp-formato').value;
    const c = { acao: 'laboratorio_importar', formato };
    if (arq) {
      if (/\.fzz$/i.test(arq.name)) { erro('.fzz é compactado: informe o caminho no disco'); return false; }
      c.conteudo = await lerArquivo(arq, true);
      if (formato === 'auto' && /\.ino$/i.test(arq.name)) c.formato = 'arduino';
      if (formato === 'auto' && /\.ini$/i.test(arq.name)) c.formato = 'platformio';
    } else if (caminho) c.caminho = caminho;
    else { erro('escolha um arquivo ou informe o caminho'); return false; }
    await importar(c);
  });
}
async function importar(c) {
  const d = await pedir(c);
  if (d.dispositivo && d.codigo) {
    try { localStorage.setItem(chaveCodigo(d.dispositivo), d.codigo); } catch (_) { /* sem armazenamento */ }
    await pedir({ acao: 'codigo_definir', dispositivo: d.dispositivo, codigo: d.codigo }).catch(() => {});
  }
  const est = await (await fetch('/api/estado')).json();
  if (d.dispositivo) vista = { tipo: 'bancada', dispositivo: d.dispositivo };
  aplicarEstado(est);
  aviso(`Importado em ${d.dispositivo || 'novo dispositivo'}` + (d.avisos && d.avisos.length ? ` (${d.avisos.length} aviso(s))` : ''));
  return d;
}
window.importarProjeto = importar;
function dialogoExportar() {
  const micros = microcontroladores();
  if (!micros.length) { erro('não há microcontrolador para exportar'); return; }
  abrirDialogo('Exportar bancada', (corpo) => {
    const f = campo(corpo, 'Formato', criar('select', { id: 'exp-formato' }));
    for (const [v, t] of [['wokwi', 'Wokwi (diagram.json)'], ['kicad', 'KiCad (netlist .net)'], ['svg', 'Imagem SVG da bancada'], ['png', 'Imagem PNG da bancada'], ['materiais', 'Lista de materiais (.csv)'], ['projeto', 'Projeto inteiro (.zip, com o código)']]) { const o = document.createElement('option'); o.value = v; o.textContent = t; f.appendChild(o); }
    const s = campo(corpo, 'Dispositivo', criar('select', { id: 'exp-disp' }));
    for (const d of micros) { const o = document.createElement('option'); o.value = d.id; o.textContent = d.nome; s.appendChild(o); }
    s.value = dispAtual() || micros[0].id;
  }, async (corpo) => {
    await exportar(corpo.querySelector('#exp-formato').value, corpo.querySelector('#exp-disp').value);
  });
}
async function exportar(formato, disp) {
  if (formato === 'svg' || formato === 'png' || formato === 'materiais') return exportarLocal(formato, disp);
  const d = await pedir({ acao: 'laboratorio_exportar', formato, dispositivo: disp });
  if (formato === 'projeto') {
    const bin = Uint8Array.from(atob(d.base64), (c) => c.charCodeAt(0));
    const nome = `${(estado && estado.nome ? estado.nome : 'laboratorio').replace(/[\\/:*?"<>|]+/g, '_')}.zip`;
    baixar(nome, bin, 'application/zip');
    aviso(`Exportado ${nome} (${Math.ceil(d.bytes / 1024)} KiB)`);
    return d;
  }
  const ext = d.extensao || (formato === 'kicad' ? 'net' : 'json');
  baixar(`${d.dispositivo || disp}.${ext}`, d.conteudo, ext === 'json' ? 'application/json' : 'text/plain');
  aviso(`Exportado ${d.dispositivo || disp}.${ext}` + (d.avisos && d.avisos.length ? ` (${d.avisos.length} aviso(s))` : ''));
  return d;
}
window.exportarBancada = exportar;

// SVG/PNG da bancada (com o CSS embutido, sem o cursor do agente) e lista de materiais.
function svgDaBancada() {
  const tela = $('#tela');
  const copia = tela.cloneNode(true);
  copia.querySelectorAll('#camada-cursor, .selecao, .marcado').forEach((e) => e.remove());
  const caixa = conteudo.getBBox();
  const m = 20;
  copia.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
  copia.setAttribute('viewBox', `${caixa.x - m} ${caixa.y - m} ${caixa.width + 2 * m} ${caixa.height + 2 * m}`);
  copia.setAttribute('width', Math.round(caixa.width + 2 * m));
  copia.setAttribute('height', Math.round(caixa.height + 2 * m));
  let css = '';
  for (const folha of document.styleSheets) {
    try { for (const r of folha.cssRules) css += r.cssText + '\n'; } catch (_) { /* folha de fora */ }
  }
  const estilo = document.createElementNS('http://www.w3.org/2000/svg', 'style');
  estilo.textContent = css;
  copia.insertBefore(estilo, copia.firstChild);
  const fundo = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
  for (const [k, v] of Object.entries({ x: caixa.x - m, y: caixa.y - m, width: caixa.width + 2 * m, height: caixa.height + 2 * m, fill: getComputedStyle(document.body).backgroundColor })) fundo.setAttribute(k, v);
  copia.insertBefore(fundo, estilo.nextSibling);
  return { texto: new XMLSerializer().serializeToString(copia), largura: caixa.width + 2 * m, altura: caixa.height + 2 * m };
}
function listaDeMateriais(disp) {
  const d = estado.dispositivos.find((x) => x.id === disp);
  const placa = d && catalogo.placas.find((p) => p.dispositivo === d.tipo);
  const linhas = [['quantidade', 'item', 'detalhes']];
  const td = d && (catalogo.dispositivos || []).find((t) => t.id === d.tipo);
  if (placa) linhas.push([1, (td && td.nome) || d.tipo, d.nome || d.id]);
  const grupos = new Map();
  for (const p of estado.pecas.filter((x) => x.dispositivo === disp)) {
    const tp = catalogo.pecas.find((t) => t.id === p.tipo);
    const pr = p.propriedades || {};
    const det = [pr.ohms !== undefined ? `${pr.ohms} Ω` : '', pr.cor || '', pr.pixels ? `${pr.pixels} LEDs` : '', pr.endereco || ''].filter(Boolean).join(', ');
    const chave = `${tp ? tp.nome : p.tipo}|${det}`;
    grupos.set(chave, (grupos.get(chave) || 0) + 1);
  }
  for (const [chave, n] of [...grupos].sort()) { const [nome, det] = chave.split('|'); linhas.push([n, nome, det]); }
  const fios = estado.fios.filter((f) => f.dispositivo === disp).length;
  if (fios) linhas.push([fios, 'fio jumper', '']);
  // Célula que começa com = + - @ vira fórmula no Excel/LibreOffice: os nomes vêm do laboratório
  // (pode ser de outra pessoa), então ganham um apóstrofo na frente.
  const celula = (c) => {
    let t = String(c);
    if (typeof c === 'string' && /^[=+\-@\t\r]/.test(t)) t = `'${t}`;
    return /[;"\n]/.test(t) ? `"${t.replace(/"/g, '""')}"` : t;
  };
  return linhas.map((l) => l.map(celula).join(';')).join('\r\n') + '\r\n';
}
async function exportarLocal(formato, disp) {
  if (!vista || vista.tipo !== 'bancada' || vista.dispositivo !== disp) { vista = { tipo: 'bancada', dispositivo: disp }; renderizar(); }
  if (formato === 'materiais') {
    const csv = listaDeMateriais(disp);
    baixar(`${disp}-materiais.csv`, '\ufeff' + csv, 'text/csv');
    aviso(`Lista de materiais de ${disp} exportada`);
    return { conteudo: csv };
  }
  const s = svgDaBancada();
  if (formato === 'svg') {
    baixar(`${disp}.svg`, s.texto, 'image/svg+xml');
    aviso(`Exportado ${disp}.svg`);
    return { conteudo: s.texto };
  }
  const img = new Image();
  const url = URL.createObjectURL(new Blob([s.texto], { type: 'image/svg+xml' }));
  await new Promise((ok, falha) => { img.onload = ok; img.onerror = () => falha(new Error('não consegui desenhar a bancada')); img.src = url; });
  const escala = 2;
  const c = document.createElement('canvas');
  c.width = Math.round(s.largura * escala);
  c.height = Math.round(s.altura * escala);
  c.getContext('2d').drawImage(img, 0, 0, c.width, c.height);
  URL.revokeObjectURL(url);
  const blob = await new Promise((ok) => c.toBlob(ok, 'image/png'));
  if (!blob) throw new Error('não consegui gerar o PNG');
  const u = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = u;
  a.download = `${disp}.png`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(u), 2000);
  window.__ultimoDownload = { nome: `${disp}.png`, texto: `png ${blob.size} bytes` };
  aviso(`Exportado ${disp}.png`);
  return { bytes: blob.size };
}

// ---------------------------------------------------------------- aula e gravação
let gravando = false;
function itemAula(texto, classe) {
  const li = document.createElement('li');
  if (classe) li.className = classe;
  li.textContent = texto;
  return li;
}
function mostrarAula(a, rel) {
  const c = $('#aula-conteudo');
  c.textContent = '';
  $('#aula-corrigir').disabled = !a;
  $('#aula-fechar').disabled = !a;
  if (!a) {
    const p = document.createElement('p');
    p.className = 'dica';
    p.textContent = 'Nenhuma aula aberta.';
    c.appendChild(p);
    return;
  }
  const h = document.createElement('h3');
  h.textContent = a.titulo;
  c.appendChild(h);
  const en = document.createElement('p');
  en.className = 'enunciado';
  en.textContent = a.enunciado;
  c.appendChild(en);
  if (rel) {
    const nota = document.createElement('p');
    nota.className = rel.aprovado ? 'nota ok' : 'nota falhou';
    nota.textContent = `Nota ${rel.nota} de 100 — ${rel.aprovado ? 'aprovado' : 'não aprovado'}`;
    c.appendChild(nota);
  }
  const ul = document.createElement('ul');
  ul.className = 'checagens';
  const porId = {};
  if (rel) for (const i of rel.itens) porId[i.id] = i;
  for (const ch of a.checagens) {
    const r = porId[ch.id];
    const li = itemAula(`${r ? (r.ok ? '✓' : '✗') : '•'} ${ch.descricao}`, r ? (r.ok ? 'ok' : 'falhou') : '');
    if (r && r.detalhe) {
      const d = document.createElement('div');
      d.className = 'dica';
      d.textContent = r.detalhe;
      li.appendChild(d);
    }
    ul.appendChild(li);
  }
  c.appendChild(ul);
  if (rel) for (const av of rel.avisos || []) c.appendChild(itemAula(`aviso: ${av}`, 'dica'));
}
let aulaAberta = null;
function dialogoAula() {
  abrirDialogo('Abrir aula', (corpo) => {
    campo(corpo, 'Roteiro (roteiro.json)', criar('input', { type: 'file', id: 'aula-arquivo', accept: '.json' }));
    campo(corpo, 'ou caminho no disco', criar('input', { type: 'text', id: 'aula-caminho', class: 'mono' }));
  }, async (corpo) => {
    const arq = corpo.querySelector('#aula-arquivo').files[0];
    const caminho = corpo.querySelector('#aula-caminho').value.trim();
    const c = { acao: 'aula_abrir' };
    if (arq) c.roteiro = await lerArquivo(arq, true);
    else if (caminho) c.caminho = caminho;
    else { erro('escolha o roteiro ou informe o caminho'); return false; }
    aulaAberta = await pedir(c);
    mostrarAula(aulaAberta, null);
    mostrarAbaLateral('aula');
  });
}
async function corrigirAula() {
  const b = $('#aula-corrigir');
  b.disabled = true;
  b.textContent = 'Corrigindo…';
  try {
    const rel = await pedir({ acao: 'aula_corrigir' });
    mostrarAula(aulaAberta, rel);
  } catch (e) { erro(e); } finally {
    b.textContent = 'Corrigir';
    b.disabled = !aulaAberta;
  }
}
async function alternarGravacao() {
  try {
    if (!gravando) {
      await pedir({ acao: 'sessao_gravar' });
      gravando = true;
      aviso('Gravando a sessão');
    } else {
      const d = await pedir({ acao: 'sessao_parar' });
      gravando = false;
      aviso(`Sessão salva: ${d.caminho} (${d.comandos} comandos)`);
    }
  } catch (e) { erro(e); }
  $('#btn-gravar').classList.toggle('gravando', gravando);
  $('#btn-gravar').innerHTML = gravando ? '&#9632; Parar' : '&#9679; Gravar';
}
function dialogoReproduzir() {
  abrirDialogo('Reproduzir sessão', (corpo) => {
    campo(corpo, 'Arquivo .sessao.json ou nome salvo', criar('input', { type: 'text', id: 'rep-caminho', class: 'mono' }));
  }, async (corpo) => {
    const caminho = corpo.querySelector('#rep-caminho').value.trim();
    if (!caminho) { erro('informe o caminho ou o nome'); return false; }
    const d = await pedir({ acao: 'sessao_reproduzir', caminho });
    if (d.igual) aviso(`Reprodução igual à gravação (${d.eventos} eventos)`);
    else erro(`Reprodução diferente: ${d.divergencia || ''}`);
  });
}

// ---------------------------------------------------------------- abas
function mostrarAbaInferior(nome) {
  abaInferior = nome;
  document.querySelectorAll('.aba-inf').forEach((b) => b.classList.toggle('ativa', b.dataset.aba === nome));
  for (const n of ['serial', 'plotter', 'logica', 'saida']) $(`#painel-${n}`).classList.toggle('oculto', n !== nome);
  if (nome === 'plotter') desenharPlotter();
  if (nome === 'logica') desenharLogica();
  if (nome === 'serial') mostrarSerial();
}
function mostrarAbaLateral(nome) {
  abaLateral = nome;
  document.querySelectorAll('.aba-lat').forEach((b) => b.classList.toggle('ativa', b.dataset.aba === nome));
  for (const n of ['codigo', 'peca', 'atividade', 'aula']) $(`#lat-${n}`).classList.toggle('oculto', n !== nome);
  if (nome === 'peca') atualizarPainelPeca(false);
}

// Chamado por app.js a cada renderização.
function aoRenderizar() {
  atualizarBarraExec();
  sincronizarEditor();
  atualizarVivo();
  if (dispAtual()) {
    mostrarSerial();
    if (abaInferior === 'plotter') desenharPlotter();
    if (abaInferior === 'logica') desenharLogica();
  }
  if (abaLateral === 'peca') atualizarPainelPeca(pecaDoPainel === (selecionado && selecionado.id));
}

// ---------------------------------------------------------------- ligações
editor = Editor.criar($('#editor'), { aoCompilar: compilar, aoSalvar: () => { salvarCodigo().then(() => aviso('Código guardado no laboratório')); } });
$('#editor').addEventListener('focusout', salvarCodigo);
$('#btn-firmware').onclick = dialogoFirmware;
$('#btn-compilar').onclick = compilar;
$('#codigo-compilar').onclick = compilar;
$('#codigo-modelo').onclick = () => { const d = dispAtual(); if (d && confirm('Trocar o código pelo exemplo da placa?')) { editor.definir(MODELOS[tipoDoDispositivo(d)] || ''); salvarCodigo(); } };
$('#btn-executar').onclick = () => acaoExec('executar');
$('#btn-pausar').onclick = () => acaoExec('pausar');
$('#btn-reiniciar').onclick = () => { const d = dispAtual(); if (d) reiniciarSerial(d); acaoExec('reiniciar'); };
$('#vel-exec').onchange = aoMudarVelocidade;
$('#serial-enviar').onclick = enviarSerial;
$('#serial-porta').onchange = () => {
  portaSerial = Number($('#serial-porta').value) || 0;
  const d = dispAtual();
  if (d && portaSerial && execs[d]) lerUartExtra(d, portaSerial);
  mostrarSerial();
};
$('#serial-entrada').addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); enviarSerial(); } });
$('#serial-limpar').onclick = () => {
  const d = dispAtual();
  if (!d) return;
  if (portaSerial) { const ex = serialExtra[`${d}:${portaSerial}`]; if (ex) ex.texto = ''; } else if (serial[d]) serial[d].texto = '';
  mostrarSerial();
};
$('#logica-limpar').onclick = () => { const d = dispAtual(); if (d) traco[d] = []; desenharLogica(); };
$('#logica-vcd').onclick = exportarVcd;
$('#logica-janela').onchange = desenharLogica;
$('#btn-importar').onclick = dialogoImportar;
$('#aula-abrir').onclick = dialogoAula;
$('#aula-corrigir').onclick = corrigirAula;
$('#aula-fechar').onclick = async () => { try { await pedir({ acao: 'aula_fechar' }); aulaAberta = null; mostrarAula(null); } catch (e) { erro(e); } };
$('#btn-gravar').onclick = alternarGravacao;
$('#btn-reproduzir').onclick = dialogoReproduzir;
$('#btn-exportar').onclick = dialogoExportar;
document.querySelectorAll('.aba-inf').forEach((b) => { b.onclick = () => mostrarAbaInferior(b.dataset.aba); });
document.querySelectorAll('.aba-lat').forEach((b) => { b.onclick = () => mostrarAbaLateral(b.dataset.aba); });
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape' && !$('#dialogo').classList.contains('oculto')) $('#dialogo').classList.add('oculto');
});
window.addEventListener('resize', () => { if (abaInferior === 'plotter') desenharPlotter(); if (abaInferior === 'logica') desenharLogica(); });
