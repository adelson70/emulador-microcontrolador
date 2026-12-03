'use strict';
// Modo Simulação (D14, estilo Packet Tracer) e painel de eventos de rede.
// Arquivo próprio: o app.js só repassa as mensagens `rede` do WebSocket (window.simulacao.receber).
// Os comandos vão por POST /api/comando (mesmo caminho do MCP): simulacao, eventos, rede_publicar.
// Visual chapado (docs/04); estilos ficam aqui para não mexer no estilo.css.

(() => {
  const PROTOCOLOS = ['arp', 'dhcp', 'dns', 'icmp', 'udp', 'tcp', 'http', 'mqtt', 'espnow'];
  const NOME = { arp: 'ARP', dhcp: 'DHCP', dns: 'DNS', icmp: 'ICMP', udp: 'UDP', tcp: 'TCP', http: 'HTTP', mqtt: 'MQTT', espnow: 'ESP-NOW', outro: 'outro' };
  const COR = { arp: '#6F6B62', dhcp: '#2B5BB8', dns: '#7A4FB5', icmp: '#2E9E5B', udp: '#B7791F', tcp: '#23221F', http: '#E86A17', mqtt: '#C62828', espnow: '#1F8A8A', outro: '#6F6B62' };
  const MAX_LISTA = 80;

  const s = {
    ativa: false,
    filtro: null, // null = todos
    retidos: [],
    entregues: [],
    ao_vivo: [], // eventos do Tempo real
    ultimoId: 0,
    ultimaMsg: 0,
    publicacoes: [],
    ocupado: false,
  };

  const css = `
  #sim-botao, #sim-controles button { white-space: nowrap; }
  #sim-captura.ligado { background: #C62828; border-color: #C62828; color: #fff; }
  #sim-botao.ligado { background: var(--info); border-color: var(--info); color: #fff; font-weight: 600; }
  #sim-painel h3 { display: flex; align-items: center; gap: 6px; }
  #sim-controles { display: flex; gap: 6px; flex-wrap: wrap; margin: 4px 0 6px; }
  #sim-controles button[disabled] { opacity: .45; cursor: default; }
  #sim-filtro { display: flex; flex-wrap: wrap; gap: 4px 8px; font-size: 12px; margin-bottom: 6px; color: var(--suave); }
  #sim-filtro label { display: flex; align-items: center; gap: 3px; }
  #sim-lista { list-style: none; margin: 0; padding: 0; max-height: 300px; overflow-y: auto; font-size: 12px; }
  #sim-lista li { display: grid; grid-template-columns: 54px 58px 1fr; gap: 4px; padding: 3px 2px; border-bottom: 1px solid var(--borda); cursor: pointer; }
  #sim-lista li.retido { background: #EEF3FB; }
  #sim-lista li.retido.proximo { outline: 2px solid var(--info); }
  #sim-lista .t { color: var(--suave); font-variant-numeric: tabular-nums; }
  #sim-lista .p { font-weight: 700; }
  #sim-lista .r { grid-column: 1 / -1; color: var(--suave); padding-left: 4px; }
  #sim-detalhe { font-size: 11px; background: #F7F5F0; border: 1px solid var(--borda); border-radius: 6px; padding: 6px; white-space: pre-wrap; margin-top: 6px; }
  #sim-publicacoes a { color: var(--info); }
  .pacote-sim { pointer-events: none; }
  `;

  function el(tag, attrs = {}, pai = null, texto = null) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
    if (texto !== null) e.textContent = texto;
    if (pai) pai.appendChild(e);
    return e;
  }

  async function pedir(c) {
    const r = await fetch('/api/comando', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ator: 'usuario', comando: c }),
    });
    const j = await r.json();
    if (!j.ok) throw new Error(j.erro);
    return j.resultado;
  }

  // Aviso (azul) e erro (vermelho) com os mesmos toasts do resto da interface.
  function avisar(msg) {
    if (typeof aviso === 'function') aviso(msg);
    else if (typeof toast === 'function') toast(msg);
  }
  function falhou(msg) {
    if (typeof erro === 'function') erro(msg);
    else avisar(msg);
  }

  // ------------------------------------------------------------ montagem
  const estilo = el('style', {}, document.head, css);
  void estilo;

  const botao = el('button', { id: 'sim-botao', class: 'aba', title: 'Tempo real ⇄ Simulação (relógio parado, pacote a pacote)' }, null, 'Simulação');
  const barra = document.querySelector('#barra');
  const espaco = barra && barra.querySelector('.espaco');
  if (barra) barra.insertBefore(botao, espaco);

  const painel = el('section', { id: 'sim-painel' });
  const lateral = document.querySelector('#lateral');
  if (lateral) lateral.insertBefore(painel, lateral.firstChild);
  const h = el('h3', {}, painel);
  const tituloEl = el('span', {}, h, 'Eventos de rede');
  const contador = el('span', { class: 'contador' }, h, '0');
  const controles = el('div', { id: 'sim-controles' }, painel);
  const bPasso = el('button', { title: 'Entrega o próximo pacote (anda o tempo até aparecer um)' }, controles, 'Passo');
  const bDez = el('button', { title: 'Dez passos' }, controles, '10 passos');
  const bLimpar = el('button', { title: 'Limpa a lista (só na tela)' }, controles, 'limpar');
  const bCaptura = el('button', { id: 'sim-captura', title: 'Grava os quadros de todas as redes para abrir no Wireshark (começa do zero)' }, controles, '● Capturar');
  const bPcap = el('button', { id: 'sim-pcap', title: 'Baixa a captura em .pcap' }, controles, 'Baixar .pcap');
  const filtroEl = el('div', { id: 'sim-filtro' }, painel);
  const caixas = {};
  for (const p of PROTOCOLOS) {
    const l = el('label', {}, filtroEl);
    caixas[p] = el('input', { type: 'checkbox', 'data-p': p }, l);
    caixas[p].checked = true;
    l.appendChild(document.createTextNode(NOME[p]));
  }
  const lista = el('ul', { id: 'sim-lista' }, painel);
  const detalhe = el('div', { id: 'sim-detalhe', hidden: '' }, painel);
  const pubs = el('div', { id: 'sim-publicacoes' }, painel);

  // ------------------------------------------------------------ desenho
  function tempo(us) {
    const s1 = (us || 0) / 1e6;
    return s1 < 60 ? s1.toFixed(3) + ' s' : `${Math.floor(s1 / 60)}:${(s1 % 60).toFixed(1).padStart(4, '0')}`;
  }

  function filtroAtual() {
    const marcados = PROTOCOLOS.filter((p) => caixas[p].checked);
    return marcados.length === PROTOCOLOS.length ? null : marcados;
  }

  function passaFiltro(e) {
    const f = filtroAtual();
    return !f || f.includes(e.protocolo);
  }

  function linha(e, classe) {
    const li = el('li', { class: classe, title: `${e.origem} → ${e.destino} (${e.tamanho} bytes)` });
    el('span', { class: 't' }, li, tempo(e.instante_us));
    el('span', { class: 'p', style: `color:${COR[e.protocolo] || COR.outro}` }, li, NOME[e.protocolo] || e.protocolo);
    el('span', {}, li, `${e.de || e.origem} → ${e.para || e.destino}`);
    el('span', { class: 'r' }, li, e.resumo);
    li.addEventListener('click', () => {
      detalhe.hidden = false;
      detalhe.textContent = JSON.stringify(e, null, 2);
    });
    return li;
  }

  function desenhar() {
    botao.classList.toggle('ligado', s.ativa);
    bPasso.disabled = !s.ativa || s.ocupado;
    bDez.disabled = !s.ativa || s.ocupado;
    tituloEl.textContent = s.ativa ? 'Simulação' : 'Eventos de rede';
    lista.textContent = '';
    if (s.ativa) {
      contador.textContent = String(s.retidos.length);
      contador.title = 'pacotes retidos';
      const ent = s.entregues.slice(-MAX_LISTA);
      for (const e of ent) lista.appendChild(linha(e, e.estado));
      s.retidos.forEach((e, i) => lista.appendChild(linha(e, 'retido' + (i === 0 ? ' proximo' : ''))));
    } else {
      const vivos = s.ao_vivo.filter(passaFiltro).slice(-MAX_LISTA);
      contador.textContent = String(vivos.length);
      contador.title = 'eventos na lista';
      for (const e of vivos) lista.appendChild(linha(e, ''));
    }
    lista.scrollTop = lista.scrollHeight;
    pubs.textContent = '';
    if (s.publicacoes.length) {
      el('h3', {}, pubs, 'Portas publicadas');
      for (const p of s.publicacoes) {
        const d = el('div', {}, pubs);
        d.appendChild(document.createTextNode(`${p.dispositivo}:${p.porta} → `));
        if (p.url) el('a', { href: p.url, target: '_blank', rel: 'noopener' }, d, p.url);
        else d.appendChild(document.createTextNode(`${p.protocolo} ${p.porta_pc}`));
      }
    }
  }

  // Pacote ◆ andando pelo link no Mapa, colorido pelo protocolo.
  function animarPacote(e) {
    if (typeof estado === 'undefined' || !estado || typeof vista === 'undefined' || vista.tipo !== 'mapa') return;
    const camada = document.querySelector('#camada-conteudo');
    const porId = Object.fromEntries(estado.dispositivos.map((d) => [d.id, d]));
    const a = porId[e.de];
    let b = porId[e.para];
    if (!b && e.para === 'todos') b = porId[e.roteador];
    if (!a || !b || !camada) return;
    const g = document.createElementNS('http://www.w3.org/2000/svg', 'g');
    g.setAttribute('class', 'pacote-sim');
    const r = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
    r.setAttribute('x', -8); r.setAttribute('y', -8); r.setAttribute('width', 16); r.setAttribute('height', 16);
    r.setAttribute('transform', 'rotate(45)');
    r.setAttribute('fill', COR[e.protocolo] || COR.outro);
    g.appendChild(r);
    camada.appendChild(g);
    const ini = performance.now(), dur = 700;
    const passo = (t) => {
      const k = Math.min(1, (t - ini) / dur);
      g.setAttribute('transform', `translate(${a.x + (b.x - a.x) * k} ${a.y + (b.y - a.y) * k})`);
      if (k < 1) requestAnimationFrame(passo); else setTimeout(() => g.remove(), 150);
    };
    requestAnimationFrame(passo);
  }

  // ------------------------------------------------------------ dados
  function aplicarSimulacao(sim) {
    if (!sim) return;
    s.ativa = !!sim.ativa;
    if (sim.retidos) s.retidos = sim.retidos;
    if (sim.entregues) s.entregues = sim.entregues;
    if (sim.filtro !== undefined) {
      const f = sim.filtro ? sim.filtro.map((n) => n.toLowerCase().replace('-', '')) : null;
      for (const p of PROTOCOLOS) caixas[p].checked = !f || f.includes(p);
    }
  }

  function receber(d) {
    s.ultimaMsg = Date.now();
    if (Array.isArray(d.eventos) && d.eventos.length) {
      s.ao_vivo.push(...d.eventos);
      if (s.ao_vivo.length > 2000) s.ao_vivo.splice(0, s.ao_vivo.length - 2000);
      s.ultimoId = Math.max(s.ultimoId, d.eventos[d.eventos.length - 1].id || 0);
    }
    aplicarSimulacao(d.simulacao);
    desenhar();
  }

  function estadoRede(rede) {
    if (!rede) return;
    s.publicacoes = rede.publicacoes || [];
    if (rede.simulacao) s.ativa = !!rede.simulacao.ativa;
    desenhar();
  }

  async function passos(n) {
    if (s.ocupado) return;
    s.ocupado = true;
    desenhar();
    try {
      const r = await pedir({ acao: 'simulacao', passos: n });
      aplicarSimulacao(r.dados);
      for (const e of r.dados.passos || []) animarPacote(e);
      if (!(r.dados.passos || []).length) avisar(r.mensagem);
    } catch (e) { falhou(e.message); }
    s.ocupado = false;
    desenhar();
  }

  botao.addEventListener('click', async () => {
    try {
      const r = await pedir({ acao: 'simulacao', ligar: !s.ativa, protocolos: filtroAtual() || [] });
      aplicarSimulacao(r.dados);
      avisar(r.mensagem);
    } catch (e) { falhou(e.message); }
    desenhar();
  });
  bPasso.addEventListener('click', () => passos(1));
  bDez.addEventListener('click', () => passos(10));
  bLimpar.addEventListener('click', () => { s.ao_vivo = []; detalhe.hidden = true; desenhar(); });
  let capturando = false;
  function desenharCaptura() {
    bCaptura.textContent = capturando ? '■ Parar captura' : '● Capturar';
    bCaptura.classList.toggle('ligado', capturando);
  }
  bCaptura.addEventListener('click', async () => {
    try {
      const r = await pedir({ acao: 'rede_captura', ligar: !capturando });
      capturando = !!r.dados.ligada;
      avisar(r.mensagem);
    } catch (e) { falhou(e.message); }
    desenharCaptura();
  });
  bPcap.addEventListener('click', async () => {
    try {
      const r = await pedir({ acao: 'rede_captura', exportar: true });
      if (!r.dados.quadros) { avisar('a captura está vazia: ligue "● Capturar" e rode o firmware'); return; }
      const bin = Uint8Array.from(atob(r.dados.base64), (c) => c.charCodeAt(0));
      const url = URL.createObjectURL(new Blob([bin], { type: 'application/vnd.tcpdump.pcap' }));
      const a = el('a', { href: url, download: 'rede.pcap' }, document.body);
      window.__ultimoDownload = { nome: 'rede.pcap', texto: bin };
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 5000);
      avisar(`rede.pcap: ${r.dados.quadros} quadro(s)`);
    } catch (e) { falhou(e.message); }
  });
  // Várias caixas marcadas em seguida viram um pedido só (a ordem das respostas não importa).
  let esperaFiltro = null;
  filtroEl.addEventListener('change', () => {
    desenhar();
    clearTimeout(esperaFiltro);
    esperaFiltro = setTimeout(async () => {
      try {
        const r = await pedir({ acao: 'simulacao', protocolos: filtroAtual() || [] });
        aplicarSimulacao(r.dados);
      } catch (e) { falhou(e.message); }
      desenhar();
    }, 300);
  });

  // Sem mensagens `rede` pelo WebSocket (navegador de teste, conexão caída), busca por HTTP.
  setInterval(async () => {
    if (Date.now() - s.ultimaMsg < 3000) return;
    try {
      const r = await pedir({ acao: 'eventos', desde: s.ultimoId, limite: 200 });
      const d = r.dados;
      if (d.eventos.length) s.ao_vivo.push(...d.eventos);
      s.ultimoId = d.ultimo_id || s.ultimoId;
      aplicarSimulacao(d.simulacao);
      const e = await pedir({ acao: 'rede_estado' });
      s.publicacoes = e.dados.publicacoes || [];
      desenhar();
    } catch (_) { /* app fechado */ }
  }, 1500);

  window.simulacao = { receber, estadoRede, passos, animarPacote, _s: s };
  desenhar();
})();
