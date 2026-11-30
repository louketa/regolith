// núcleo: ponte com o regolith-api, tema, helpers de DOM e os primitivos das telas
(() => {
  const R = (window.R = { last: {}, hist: { watts: [], temp: [], util: [] }, themes: [], views: {}, sections: {} });
  const $ = (s, r = document) => r.querySelector(s);
  R.$ = $;
  R.$$ = (s, r = document) => [...r.querySelectorAll(s)];

  R.h = (tag, props, ...kids) => {
    const el = document.createElement(tag);
    for (const [k, v] of Object.entries(props || {})) {
      if (v == null || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
      else if (k === 'html') el.innerHTML = v;
      else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
      else el.setAttribute(k, v === true ? '' : v);
    }
    for (const kid of kids.flat(9)) {
      if (kid == null || kid === false) continue;
      el.append(kid.nodeType ? kid : document.createTextNode(kid));
    }
    return el;
  };
  const h = R.h;

  // ---------- ponte ----------
  const pending = new Map();
  const listeners = {};
  let seq = 0;

  R.rpc = (cmd, args = {}, timeout = 20000) =>
    new Promise((resolve, reject) => {
      const id = ++seq;
      const t = setTimeout(() => {
        pending.delete(id);
        reject(new Error('o backend não respondeu a tempo'));
      }, timeout);
      pending.set(id, { resolve, reject, t });
      window.ipc.postMessage(JSON.stringify({ id, cmd, args }));
    });

  R.on = (ev, fn) => {
    (listeners[ev] ||= new Set()).add(fn);
    return () => listeners[ev].delete(fn);
  };
  R.emit = (ev, data) => (listeners[ev] || []).forEach((f) => f(data));

  window.__rx = (m) => {
    if (m.event) {
      R.last[m.event] = m.data;
      R.emit(m.event, m.data);
      return;
    }
    const p = pending.get(m.id);
    if (!p) return;
    pending.delete(m.id);
    clearTimeout(p.t);
    m.ok ? p.resolve(m.data) : p.reject(new Error(m.error || 'erro'));
  };
  window.__down = (why) => R.emit('down', why);
  window.__maxState = (max) => R.emit('maxstate', max);
  R.host = (cmd) => window.ipc.postMessage('@' + cmd);

  // ---------- janela escondida e configurações ----------
  // `__host`: estado das opções da janela (host.json); `__vis`: a janela foi escondida/minimizada ou voltou
  R.hostState = null;
  R.visible = true;
  const kicks = new Set();
  window.__host = (state, err) => {
    R.hostState = state;
    R.emit('host', { state, err: err || '' });
    syncTopics();
  };
  window.__vis = (on) => {
    R.visible = on;
    syncTopics();
    if (on) kicks.forEach((k) => k());
  };
  // com "pausar quando oculta" ligado, nada atualiza enquanto a janela está escondida ou minimizada
  R.paused = () => R.visible === false && !!(R.hostState && R.hostState.pause_hidden);

  // opções compartilhadas com o TUI (settings.toml): animações e tela inicial
  R.settings = { animacoes: true, inicio: 'home' };
  R.applySettings = (v) => {
    R.settings = { ...R.settings, ...v };
    document.documentElement.classList.toggle('no-motion', !R.settings.animacoes);
    try { localStorage.setItem('regolith.settings', JSON.stringify(R.settings)); } catch (e) {}
    if (R.onSettings) R.onSettings();
  };
  try { R.applySettings(JSON.parse(localStorage.getItem('regolith.settings') || '{}')); } catch (e) {}

  // histórico da GPU: uma amostra por segundo, 90 no máximo (o evento só chega quando algo muda)
  let lastTick = 0;
  setInterval(() => {
    const s = topicsInUse.has('gpu') && !R.paused() && R.last.gpu && R.last.gpu.sample;
    if (!s) return;
    const now = Date.now();
    // voltou depois de um tempo fora: o histórico antigo não é mais "os últimos 90 s"
    if (now - lastTick > 5000) Object.values(R.hist).forEach((a) => (a.length = 0));
    lastTick = now;
    for (const [k, v] of [['watts', s.watts], ['temp', s.temp], ['util', s.util]]) {
      const a = R.hist[k];
      a.push(v);
      if (a.length > 90) a.shift();
    }
  }, 1000);

  // assina um tópico: entrega o último valor na hora (cache ou busca) e cada mudança depois
  const topicsInUse = new Map();
  R.feed = (topic, cb) => {
    const off = R.on(topic, cb);
    topicsInUse.set(topic, (topicsInUse.get(topic) || 0) + 1);
    syncTopics();
    if (R.last[topic] !== undefined) cb(R.last[topic]);
    R.rpc(topic)
      .then((d) => {
        R.last[topic] = d;
        cb(d);
      })
      .catch(() => {});
    return () => {
      off();
      const n = (topicsInUse.get(topic) || 1) - 1;
      n ? topicsInUse.set(topic, n) : topicsInUse.delete(topic);
      syncTopics();
    };
  };
  let syncTimer = 0;
  function syncTopics() {
    clearTimeout(syncTimer);
    syncTimer = setTimeout(() => R.rpc('subscribe', { topics: R.paused() ? [] : [...topicsInUse.keys()] }).catch(() => {}), 30);
  }
  R.resubscribe = syncTopics;

  // ---------- tema ----------
  const VARS = ['bg', 'bg_alt', 'bg_deep', 'fg', 'dim', 'subtle', 'line', 'sel', 'sel_fg', 'accent1', 'accent2', 'accent_fg', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan'];
  R.applyColors = (colors, kind) => {
    const st = document.documentElement.style;
    colors = { ...colors, ...Contrast.fix(colors, kind) };
    for (const k of [...VARS, 'x_accent1', 'x_accent2', 'x_green', 'x_yellow', 'x_red', 'x_blue']) if (colors[k]) st.setProperty('--' + k.replace(/_/g, '-'), colors[k]);
    st.setProperty('color-scheme', kind === 'light' ? 'light' : 'dark');
    document.documentElement.dataset.kind = kind || 'dark';
    return colors;
  };
  R.applyTheme = (p, persist = true) => {
    const shown = R.applyColors(p.colors, p.kind);
    if (persist) {
      try {
        localStorage.setItem('regolith.colors', JSON.stringify(shown));
      } catch (e) {}
    }
  };
  R.currentTheme = () => R.themes.find((t) => t.name === R.themeName);

  R.loadThemes = async () => {
    const d = await R.rpc('themes');
    R.themes = d.list;
    R.themeName = d.current;
    const cur = R.currentTheme();
    if (cur) R.applyTheme(cur);
    R.emit('theme', R.themeName);
    return d;
  };

  // troca de tema: o visual muda na hora (revelação em círculo a partir do clique) e o `theme set` real roda por trás
  R.setTheme = async (name, origin) => {
    const next = R.themes.find((t) => t.name === name);
    if (!next || name === R.themeName) return;
    const prev = R.currentTheme();
    const swap = () => R.applyTheme(next);
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('no-motion');
    if (document.startViewTransition && !reduced) {
      const x = origin ? origin.x : innerWidth / 2;
      const y = origin ? origin.y : innerHeight / 2;
      const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
      const vt = document.startViewTransition(swap);
      await vt.ready.catch(() => {});
      document.documentElement.animate(
        { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
        { duration: 750, easing: 'cubic-bezier(.22,.8,.2,1)', pseudoElement: '::view-transition-new(root)' }
      );
    } else swap();
    R.themeName = name;
    R.emit('theme', name);
    try {
      await R.rpc('theme_set', { name }, 90000);
      R.toast(`Tema ${next.label} aplicado em tudo`, 'ok');
    } catch (e) {
      R.themeName = prev ? prev.name : name;
      if (prev) R.applyTheme(prev);
      R.emit('theme', R.themeName);
      R.toast('Tema não aplicou: ' + e.message, 'err');
    }
  };

  // ---------- componentes ----------
  R.toast = (msg, kind = 'info') => {
    const t = h('div', { class: 'toast ' + kind }, h('i'), h('span', {}, msg));
    $('#toasts').append(t);
    setTimeout(() => {
      t.classList.add('out');
      setTimeout(() => t.remove(), 400);
    }, kind === 'err' ? 6000 : 3200);
  };

  // anel de progresso com transição suave
  R.ring = ({ size = 120, stroke = 10, color = 'var(--accent1)', label = '', unit = '' }) => {
    const r = (size - stroke) / 2;
    const c = 2 * Math.PI * r;
    const ns = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox', `0 0 ${size} ${size}`);
    svg.setAttribute('class', 'ring-svg');
    const mk = (cls, stk) => {
      const e = document.createElementNS(ns, 'circle');
      e.setAttribute('cx', size / 2);
      e.setAttribute('cy', size / 2);
      e.setAttribute('r', r);
      e.setAttribute('fill', 'none');
      e.setAttribute('stroke-width', stroke);
      e.setAttribute('stroke-linecap', 'round');
      e.setAttribute('class', cls);
      if (stk) e.setAttribute('stroke', stk);
      return e;
    };
    const track = mk('ring-track');
    const bar = mk('ring-bar', color);
    bar.style.strokeDasharray = c;
    bar.style.strokeDashoffset = c;
    svg.append(track, bar);
    const val = h('div', { class: 'ring-val' }, '–');
    const sub = h('div', { class: 'ring-sub' }, label);
    const el = h('div', { class: 'ring', style: { width: size + 'px', height: size + 'px' } }, svg, h('div', { class: 'ring-center' }, val, sub));
    return {
      el,
      set(frac, text) {
        bar.style.strokeDashoffset = c * (1 - Math.max(0, Math.min(1, frac)));
        if (text != null) val.textContent = text + unit;
      },
      color(c2) {
        bar.setAttribute('stroke', c2);
      },
    };
  };

  // controle segmentado: options = [[chave, rótulo], ...]
  R.seg = (options, value, onchange) => {
    const btns = options.map(([k, t]) => h('button', { class: k === value ? 'on' : '', 'aria-pressed': k === value ? 'true' : 'false', 'data-k': k, onclick: () => set(k, true) }, t));
    const el = h('div', { class: 'seg' }, btns);
    function set(k, fire) {
      btns.forEach((b) => {
        b.classList.toggle('on', b.dataset.k === k);
        b.setAttribute('aria-pressed', b.dataset.k === k ? 'true' : 'false');
      });
      if (fire) onchange(k);
    }
    return {
      el,
      set: (k) => set(k, false),
      label: (k, t) => {
        const b = btns.find((x) => x.dataset.k === k);
        if (b) b.textContent = t;
      },
    };
  };

  // ---------- primitivos das telas (estilo no ui.css) ----------
  R.kbd = (k) => h('kbd', {}, k);
  R.chip = (text, tone, props) => h('span', { class: 'chip' + (tone ? ' ' + tone : ''), ...props }, text);
  // botão: { icon, kbd, tone (primary|danger|ok|quiet), small, title, disabled }
  R.btn = (label, onclick, o = {}) =>
    h('button', { class: `btn${o.tone ? ' ' + o.tone : ''}${o.small ? ' sm' : ''}`, onclick, title: o.title, disabled: o.disabled }, o.icon && R.icon(o.icon, o.small ? 12 : 14), label, o.kbd && R.kbd(o.kbd));
  // botão só com ícone: o rótulo vira aria-label e tooltip
  R.iconBtn = (icon, label, onclick, o = {}) =>
    h('button', { class: `btn icon${o.tone ? ' ' + o.tone : ''}${o.small ? ' sm' : ''}`, 'aria-label': label, title: label, onclick, disabled: o.disabled }, R.icon(icon, o.small ? 12 : 14));
  R.toggle = (on, label, onclick) => {
    const b = h('button', { class: 'switch' + (on ? ' on' : ''), role: 'switch', 'aria-checked': on ? 'true' : 'false', 'aria-label': label, onclick: (e) => { e.stopPropagation(); onclick(e); } });
    b.set = (v) => {
      b.classList.toggle('on', !!v);
      b.setAttribute('aria-checked', v ? 'true' : 'false');
    };
    return b;
  };
  // cabeçalho de tela: título, subtítulo e ações à direita
  R.head = (title, sub, ...actions) => {
    const p = h('p', {}, sub || '');
    const el = h('header', { class: 'page-head' }, h('div', {}, h('h1', {}, title), p), h('div', { class: 'grow' }), actions);
    return { el, sub: p };
  };
  // indicador: { label, tone, onclick }; set(valor, detalhe, tom)
  R.stat = ({ label, tone = '', onclick, cls = '' } = {}) => {
    const value = h('b', { class: tone }, '–');
    const detail = h('span', {}, '');
    const el = h(onclick ? 'button' : 'div', { class: 'card stat ' + cls, onclick }, h('div', { class: 'lbl' }, label), h('div', { class: 'v' }, value, detail));
    return {
      el,
      set(v, d, t) {
        value.textContent = v;
        detail.textContent = d || '';
        detail.title = d || '';
        if (t !== undefined) value.className = t;
      },
    };
  };
  // terminal: cabeçalho com rótulo, "seguir" e ações; set(linhas) pinta erros e avisos
  const LEVEL = [[/\b(error|erro|fail(ed)?|falh\w*|panic\w*|fatal)\b/i, 'bad'], [/\b(warn(ing)?|aviso)\b/i, 'warn'], [/\b(ready|ok|done|success|conclu\w+)\b/i, 'ok'], [/https?:\/\//i, 'info']];
  // erro e aviso pintam a linha toda; "ok" e endereços pintam só o trecho
  R.logLine = (line) => {
    const hit = LEVEL.find(([re]) => re.test(line));
    if (!hit) return h('div', {}, line || '\u00a0');
    const [re, tone] = hit;
    if (tone === 'bad' || tone === 'warn') return h('div', { class: tone }, line);
    const m = re.exec(line);
    const end = tone === 'info' ? line.length : m.index + m[0].length;
    return h('div', {}, line.slice(0, m.index), h('span', { class: tone }, line.slice(m.index, end)), line.slice(end));
  };
  R.term = (title, ...actions) => {
    let follow = true;
    let text = null;
    const label = h('span', { class: 'lbl grow' }, title);
    const body = h('div', { class: 'term-body', tabindex: '0' });
    const followBtn = h('button', { class: 'chip acc', 'aria-pressed': 'true', onclick: () => setFollow(!follow) }, 'seguir');
    function setFollow(v) {
      follow = v;
      followBtn.className = 'chip' + (v ? ' acc' : '');
      followBtn.setAttribute('aria-pressed', v ? 'true' : 'false');
      if (v) body.scrollTop = body.scrollHeight;
    }
    const el = h('div', { class: 'term fill' }, h('div', { class: 'term-head' }, label, followBtn, actions), body);
    return {
      el,
      body,
      title: (t) => (label.textContent = t),
      set(lines, empty = '(sem saída ainda)') {
        const next = lines.length ? lines.join('\n') : '\u0000' + empty;
        if (next === text) return;
        text = next;
        body.replaceChildren(...(lines.length ? lines.map(R.logLine) : [h('div', {}, empty)]));
        if (follow) requestAnimationFrame(() => (body.scrollTop = body.scrollHeight));
      },
    };
  };
  R.search = (placeholder, oninput, width) => {
    const input = h('input', { placeholder, 'aria-label': placeholder, spellcheck: 'false', oninput: (e) => oninput(e.target.value.toLowerCase().trim()), onkeydown: (e) => { if (e.key === 'Escape') { if (input.value) { input.value = ''; oninput(''); e.stopPropagation(); } else input.blur(); } } });
    return { el: h('label', { class: 'search', style: width ? { width } : null }, R.icon('search', 14), input), input };
  };
  R.empty = (icon, title, text) => h('div', { class: 'empty' }, icon && R.icon(icon, 36), h('h2', {}, title), text && h('div', {}, text));
  R.skeleton = () => h('div', {}, ['92%', '74%', '84%'].map((w) => h('div', { class: 'sk', style: { width: w } })));
  // painéis que o usuário abre e fecha; a escolha fica guardada nesta máquina
  const folded = {
    get: (id) => { try { return localStorage.getItem('regolith.fold.' + id) === '1'; } catch (e) { return false; } },
    set: (id, v) => { try { localStorage.setItem('regolith.fold.' + id, v ? '1' : '0'); } catch (e) {} },
  };
  // cartão que recolhe para o título. O primeiro filho é o cabeçalho; o conteúdo pode ser redesenhado à vontade.
  R.fold = (el, id) => {
    let closed = folded.get(id);
    const toggle = () => {
      closed = !closed;
      folded.set(id, closed);
      apply();
    };
    const btn = h('button', { class: 'fold-btn', 'aria-label': 'Recolher ou abrir o painel', title: 'Recolher / abrir', onclick: (e) => { e.stopPropagation(); toggle(); } });
    // clicar no próprio título também vale (menos em cima de outro botão ou campo)
    const onHead = (e) => { if (!e.target.closest('button, input, select, label, a')) toggle(); };
    function apply() {
      const head = el.firstElementChild;
      if (!head) return;
      head.classList.add('fold-head');
      head.onclick = onHead;
      if (btn.parentNode !== head) head.prepend(btn);
      // só escreve quando muda: reescrever o texto é uma mutação e chamaria o observador de novo, sem fim
      const arrow = closed ? '▸' : '▾';
      if (btn.textContent !== arrow) btn.textContent = arrow;
      btn.setAttribute('aria-expanded', closed ? 'false' : 'true');
      el.classList.toggle('folded', closed);
    }
    new MutationObserver(apply).observe(el, { childList: true, subtree: true });
    apply();
    return el;
  };
  // alça que esconde uma coluna inteira. Vai no `.md`, encostada na coluna (antes dela se for a da direita, depois se
  // for a da esquerda). Recolhe qualquer uma das duas colunas vizinhas (nunca as duas): `‹` empurra a divisória para a
  // esquerda, `›` para a direita. `other` é o nome da coluna do outro lado. A da direita responde à tecla `p`.
  R.sideHandle = (side, id, title, left = false, other = 'principal') => {
    const oid = id + '.outro';
    // qual coluna está fechada: 'side', 'other' ou ''
    let shut = folded.get(id) ? 'side' : folded.get(oid) ? 'other' : '';
    const L = left ? 'side' : 'other';
    const Rt = left ? 'other' : 'side';
    const set = (v) => {
      shut = v;
      folded.set(id, v === 'side');
      folded.set(oid, v === 'other');
      apply();
    };
    const toLeft = () => set(shut === Rt ? '' : L);
    const toRight = () => set(shut === L ? '' : Rt);
    const bL = h('button', { class: 'side-arrow', onclick: (e) => { e.stopPropagation(); toLeft(); } }, '‹');
    const bR = h('button', { class: 'side-arrow', onclick: (e) => { e.stopPropagation(); toRight(); } }, '›');
    const label = h('span', { class: 'side-title' });
    // fechada, a faixa inteira reabre
    const el = h('div', { class: 'side-handle' + (left ? ' left' : ''), onclick: () => { if (shut) set(''); } }, bL, label, bR);
    el.toggleSide = () => set(shut === 'side' ? '' : 'side');
    const name = (w) => (w === 'side' ? title : other);
    // uma coluna pode ser vizinha de duas alças (ex.: o meio da Prospecção): cada alça só liga ou desliga a sua marca
    const mark = (node, cls, on) => {
      const by = (node['_' + cls] ||= new Set());
      if (on) by.add(id);
      else by.delete(id);
      node.classList.toggle(cls, by.size > 0);
    };
    const tip = (b, w, opening) => {
      const what = `${opening ? 'Abrir' : 'Recolher'} ${name(w)}${w === 'side' && !left ? ' (p)' : ''}`;
      b.title = what;
      b.setAttribute('aria-label', what);
    };
    function apply() {
      // a outra coluna só existe no DOM depois que a alça entra no `.md`
      const peer = left ? el.nextElementSibling : el.previousElementSibling;
      mark(side, 'side-closed', shut === 'side');
      mark(side, 'side-wide', shut === 'other');
      if (peer) {
        mark(peer, 'side-closed', shut === 'other');
        mark(peer, 'side-wide', shut === 'side');
      }
      el.classList.toggle('closed', !!shut);
      label.textContent = shut ? name(shut) : '';
      bL.hidden = shut === L;
      bR.hidden = shut === Rt;
      if (shut === Rt) tip(bL, Rt, true);
      else tip(bL, L, false);
      if (shut === L) tip(bR, L, true);
      else tip(bR, Rt, false);
    }
    apply();
    queueMicrotask(apply);
    return el;
  };

  // atalhos mostrados na barra de status: [[tecla, o que faz], ...]
  R.keys = (list) => R.emit('keys', list);

  // modo de exibição global (Lista | Info): uma preferência só, vale em todas as telas com coleções
  R.mode = {
    get() {
      try { return localStorage.getItem('regolith.mode') === 'list' ? 'list' : 'info'; } catch (e) { return 'info'; }
    },
    set(m) {
      try { localStorage.setItem('regolith.mode', m); } catch (e) {}
    },
    // controle segmentado pronto para o cabeçalho da tela
    seg(onchange) {
      return R.seg([['list', 'Lista'], ['info', 'Info']], R.mode.get(), (k) => {
        R.mode.set(k);
        onchange(k);
      });
    },
  };

  // entrada escalonada dos filhos
  R.stagger = (parent, step = 45) => {
    [...parent.children].forEach((c, i) => {
      c.style.setProperty('--i', i);
      c.style.animationDelay = i * step + 'ms';
      c.classList.add('rise');
    });
    return parent;
  };

  // "há 5 min" a partir de um timestamp em segundos
  R.ago = (ts, now = Date.now() / 1000) => {
    if (!ts) return '—';
    const d = Math.max(0, now - ts);
    return d < 60 ? `${Math.floor(d)}s` : d < 3600 ? `${Math.floor(d / 60)} min` : d < 86400 ? `${Math.floor(d / 3600)} h` : `${Math.floor(d / 86400)} d`;
  };
  R.esc = (t) => String(t ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  // atualiza uma função a cada `secs` enquanto a tela existir; devolve o cancelador
  R.poll = (fn, secs) => {
    let alive = true;
    let t = 0;
    const run = async () => {
      if (!alive) return;
      if (!R.paused()) { try { await fn(); } catch (e) {} }
      if (alive) t = setTimeout(run, secs * 1000);
    };
    const kick = () => { clearTimeout(t); run(); };
    kicks.add(kick);
    run();
    return () => { alive = false; clearTimeout(t); kicks.delete(kick); };
  };
  R.fmtUptime = (s) => {
    const d = Math.floor(s / 86400);
    const hh = Math.floor((s % 86400) / 3600);
    const m = Math.floor((s % 3600) / 60);
    return d ? `${d}d ${hh}h` : hh ? `${hh}h ${m}m` : `${m}m`;
  };
  R.open = (url) => R.host('open:' + url);
})();
