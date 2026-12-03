'use strict';
// Editor de código leve, escrito para este projeto (sem biblioteca de terceiros, sem CDN — D18).
// Técnica: <textarea> transparente por cima de um <pre> com o realce de sintaxe; números de linha
// numa calha ao lado. Recuo automático, Tab/Shift+Tab, fechamento de bloco, Ctrl+Enter compila.

const Editor = (() => {
  const PALAVRAS = new Set(('if else for while do switch case default break continue return goto sizeof new delete ' +
    'class struct union enum public private protected virtual static const constexpr volatile extern inline ' +
    'typedef template typename namespace using operator this true false nullptr NULL HIGH LOW INPUT OUTPUT ' +
    'INPUT_PULLUP INPUT_PULLDOWN LED_BUILTIN').split(' '));
  const TIPOS = new Set(('void bool boolean char byte int long short float double unsigned signed size_t ' +
    'uint8_t uint16_t uint32_t uint64_t int8_t int16_t int32_t int64_t String word auto').split(' '));
  const FUNCOES = new Set(('setup loop pinMode digitalWrite digitalRead analogRead analogWrite delay ' +
    'delayMicroseconds millis micros Serial begin print println printf available read write tone noTone ' +
    'pulseIn map constrain random randomSeed attachInterrupt detachInterrupt Wire WiFi ledcAttach ledcWrite').split(' '));

  function escapar(t) {
    return t.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }

  // Tokenizador simples de C/C++ (suficiente para realce, não é um analisador).
  const RE = /(\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$))|("(?:\\.|[^"\\\n])*"?|'(?:\\.|[^'\\\n])*'?)|(^[ \t]*#[^\n]*)|(\b0x[0-9a-fA-F]+\b|\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?[uUlLfF]*\b)|([A-Za-z_]\w*)/gm;
  function realcar(texto) {
    let saida = '';
    let ultimo = 0;
    RE.lastIndex = 0;
    let m;
    while ((m = RE.exec(texto))) {
      saida += escapar(texto.slice(ultimo, m.index));
      const t = escapar(m[0]);
      let cls = null;
      if (m[1]) cls = 'tk-com';
      else if (m[2]) cls = 'tk-str';
      else if (m[3]) cls = 'tk-pre';
      else if (m[4]) cls = 'tk-num';
      else if (m[5]) cls = PALAVRAS.has(m[5]) ? 'tk-pal' : TIPOS.has(m[5]) ? 'tk-tipo' : FUNCOES.has(m[5]) ? 'tk-fun' : null;
      saida += cls ? `<span class="${cls}">${t}</span>` : t;
      ultimo = m.index + m[0].length;
      if (m[0].length === 0) RE.lastIndex++;
    }
    saida += escapar(texto.slice(ultimo));
    // linha final vazia precisa de conteúdo para o <pre> ter a mesma altura do textarea
    return saida + '\n';
  }

  function criar(raiz, opcoes = {}) {
    raiz.classList.add('editor');
    raiz.textContent = '';
    const calha = document.createElement('div');
    calha.className = 'editor-calha';
    const area = document.createElement('div');
    area.className = 'editor-area';
    const pre = document.createElement('pre');
    pre.className = 'editor-realce';
    pre.setAttribute('aria-hidden', 'true');
    const ta = document.createElement('textarea');
    ta.className = 'editor-texto';
    ta.spellcheck = false;
    ta.setAttribute('autocapitalize', 'off');
    ta.setAttribute('autocomplete', 'off');
    ta.setAttribute('wrap', 'off');
    ta.setAttribute('aria-label', 'Código do firmware');
    area.appendChild(pre);
    area.appendChild(ta);
    raiz.appendChild(calha);
    raiz.appendChild(area);

    let linhasAntes = -1;
    function atualizar() {
      pre.innerHTML = realcar(ta.value);
      const n = ta.value.split('\n').length;
      if (n !== linhasAntes) {
        linhasAntes = n;
        let s = '';
        for (let i = 1; i <= n; i++) s += i + '\n';
        calha.textContent = s;
      }
      rolar();
    }
    function rolar() {
      pre.scrollTop = ta.scrollTop;
      pre.scrollLeft = ta.scrollLeft;
      calha.scrollTop = ta.scrollTop;
    }
    function mudou() {
      atualizar();
      if (opcoes.aoMudar) opcoes.aoMudar(ta.value);
    }
    // Troca um trecho mantendo o desfazer nativo quando o navegador permite.
    function inserir(texto, ini, fim) {
      ta.focus();
      ta.setSelectionRange(ini, fim);
      let ok = false;
      try { ok = document.execCommand && document.execCommand('insertText', false, texto); } catch (_) { ok = false; }
      if (!ok) {
        ta.value = ta.value.slice(0, ini) + texto + ta.value.slice(fim);
        ta.setSelectionRange(ini + texto.length, ini + texto.length);
      }
      mudou();
    }
    function inicioLinha(pos) {
      return ta.value.lastIndexOf('\n', pos - 1) + 1;
    }

    ta.addEventListener('input', mudou);
    ta.addEventListener('scroll', rolar);
    ta.addEventListener('keydown', (ev) => {
      const v = ta.value;
      const ini = ta.selectionStart, fim = ta.selectionEnd;
      if ((ev.ctrlKey || ev.metaKey) && ev.key === 'Enter') {
        ev.preventDefault();
        if (opcoes.aoCompilar) opcoes.aoCompilar();
        return;
      }
      if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === 's') {
        ev.preventDefault();
        if (opcoes.aoSalvar) opcoes.aoSalvar(v);
        return;
      }
      if (ev.key === 'Tab') {
        ev.preventDefault();
        const a = inicioLinha(ini);
        if (ini === fim && !ev.shiftKey) { inserir('  ', ini, fim); return; }
        // recuo de várias linhas
        const bloco = v.slice(a, fim);
        const novo = ev.shiftKey ? bloco.replace(/^ {1,2}/gm, '') : bloco.replace(/^/gm, '  ');
        inserir(novo, a, fim);
        ta.setSelectionRange(a, a + novo.length);
        return;
      }
      if (ev.key === 'Enter') {
        ev.preventDefault();
        const a = inicioLinha(ini);
        const recuo = /^[ \t]*/.exec(v.slice(a, ini))[0];
        const antes = v.slice(0, ini).trimEnd();
        const extra = antes.endsWith('{') ? '  ' : '';
        if (extra && v[fim] === '}') {
          inserir('\n' + recuo + extra + '\n' + recuo, ini, fim);
          const p = ini + 1 + recuo.length + extra.length;
          ta.setSelectionRange(p, p);
        } else inserir('\n' + recuo + extra, ini, fim);
        return;
      }
      if (ev.key === '}' && ini === fim) {
        const a = inicioLinha(ini);
        const linha = v.slice(a, ini);
        if (/^ {2,}$/.test(linha)) {
          ev.preventDefault();
          inserir(linha.slice(2) + '}', a, ini);
        }
      }
    });

    return {
      valor: () => ta.value,
      definir(texto) { ta.value = texto; ta.scrollTop = 0; atualizar(); },
      focar() { ta.focus(); },
      textarea: ta,
    };
  }

  return { criar, realcar };
})();
