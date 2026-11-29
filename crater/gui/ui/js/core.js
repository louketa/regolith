// núcleo: ponte com o regolith-api, tema, helpers de DOM e componentes pequenos (anel, sparkline, tilt, toast)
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
      if (m.event === 'gpu') pushGpuHistory(m.data);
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

  function pushGpuHistory(g) {
    const s = g && g.sample;
    if (!s) return;
    for (const [k, v] of [['watts', s.watts], ['temp', s.temp], ['util', s.util]]) {
      const a = R.hist[k];
      a.push(v);
      if (a.length > 90) a.shift();
    }
  }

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
        if (topic === 'gpu') pushGpuHistory(d);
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
  const VARS = ['bg', 'bg_alt', 'bg_deep', 'fg', 'dim', 'subtle', 'line', 'sel', 'sel_fg', 'accent1', 'accent2', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan'];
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

  // sparkline suave com área
  R.spark = ({ w = 300, h: hh = 70, color = 'var(--accent2)' } = {}) => {
    const ns = 'http://www.w3.org/2000/svg';
    const id = 'sg' + Math.random().toString(36).slice(2, 7);
    const svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox', `0 0 ${w} ${hh}`);
    svg.setAttribute('preserveAspectRatio', 'none');
    svg.setAttribute('class', 'spark');
    svg.innerHTML = `<defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${color}" stop-opacity=".35"/><stop offset="1" stop-color="${color}" stop-opacity="0"/></linearGradient></defs><path class="sp-area" fill="url(#${id})"/><path class="sp-line" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" vector-effect="non-scaling-stroke"/>`;
    const area = svg.querySelector('.sp-area');
    const line = svg.querySelector('.sp-line');
    return {
      el: svg,
      set(values, max) {
        if (values.length < 2) return;
        const top = max || Math.max(...values, 1) * 1.15;
        const dx = w / (values.length - 1);
        const pts = values.map((v, i) => [i * dx, hh - 4 - (v / top) * (hh - 10)]);
        let d = `M${pts[0][0]},${pts[0][1]}`;
        for (let i = 1; i < pts.length; i++) {
          const [x0, y0] = pts[i - 1];
          const [x1, y1] = pts[i];
          const mx = (x0 + x1) / 2;
          d += ` C${mx},${y0} ${mx},${y1} ${x1},${y1}`;
        }
        line.setAttribute('d', d);
        area.setAttribute('d', `${d} L${w},${hh} L0,${hh} Z`);
      },
    };
  };

  // número que "rola" até o novo valor
  R.tween = (el, to, { dur = 600, fmt = (v) => Math.round(v) } = {}) => {
    const from = parseFloat(el.dataset.v ?? 'NaN');
    el.dataset.v = to;
    if (!isFinite(from) || matchMedia('(prefers-reduced-motion: reduce)').matches) {
      el.textContent = fmt(to);
      return;
    }
    cancelAnimationFrame(el._raf);
    const t0 = performance.now();
    const step = (t) => {
      const k = Math.min(1, (t - t0) / dur);
      const e = 1 - Math.pow(1 - k, 3);
      el.textContent = fmt(from + (to - from) * e);
      if (k < 1) el._raf = requestAnimationFrame(step);
    };
    el._raf = requestAnimationFrame(step);
  };

  // cartão que inclina para o mouse, com brilho que segue o cursor
  R.tilt = (el, max = 6) => {
    el.classList.add('tilt');
    el.addEventListener('pointermove', (e) => {
      const b = el.getBoundingClientRect();
      const px = (e.clientX - b.left) / b.width;
      const py = (e.clientY - b.top) / b.height;
      el.style.setProperty('--mx', px * 100 + '%');
      el.style.setProperty('--my', py * 100 + '%');
      el.style.setProperty('--rx', (0.5 - py) * max + 'deg');
      el.style.setProperty('--ry', (px - 0.5) * max + 'deg');
    });
    el.addEventListener('pointerleave', () => {
      el.style.setProperty('--rx', '0deg');
      el.style.setProperty('--ry', '0deg');
    });
    return el;
  };

  // controle segmentado com pílula deslizante: options = [[chave, rótulo], ...]
  R.seg = (options, value, onchange) => {
    const pill = h('i', { class: 'seg-pill' });
    const btns = options.map(([k, t]) => h('button', { class: k === value ? 'on' : '', 'data-k': k, onclick: () => set(k, true) }, t));
    const el = h('div', { class: 'seg' }, pill, btns);
    const place = () => {
      const b = btns.find((x) => x.classList.contains('on'));
      if (!b || !b.offsetWidth) return;
      pill.style.width = b.offsetWidth + 'px';
      pill.style.transform = `translateX(${b.offsetLeft - 4}px)`;
    };
    function set(k, fire) {
      btns.forEach((b) => b.classList.toggle('on', b.dataset.k === k));
      place();
      if (fire) onchange(k);
    }
    new ResizeObserver(place).observe(el);
    return {
      el,
      set: (k) => set(k, false),
      label: (k, t) => {
        btns.find((b) => b.dataset.k === k).textContent = t;
        place();
      },
    };
  };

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
