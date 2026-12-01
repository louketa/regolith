// casca: barra de título, trilho lateral, roteador com transições, conexão com o WSL
(() => {
  const { h, icon, $ } = R;
  // ordem do trilho; o grupo decide onde entra o respiro entre os itens
  const ORDER = ['wtf', 'brain', 'smith', 'daily', 'systems', 'gpu', 'bots', 'ssh', 'avisos', 'prospect', 'custom', 'calc', 'studio', 'themes', 'settings'].filter((k) => R.views[k]);
  const GROUP = { wtf: 1, brain: 1, smith: 1, daily: 1, systems: 2, gpu: 2, bots: 2, ssh: 2, avisos: 2, prospect: 3, custom: 3, calc: 3, studio: 4, themes: 4, settings: 5 };
  // chaves da tela inicial (settings.toml, as mesmas do TUI) -> rota da GUI. O antigo Início abre a Hoje.
  const START = { home: 'wtf', wtf: 'wtf', smith: 'smith', sistemas: 'systems', gpu: 'gpu', daily: 'daily', ssh: 'ssh', avisos: 'avisos', calc: 'calc' };
  const view = $('#view');
  const rail = $('#rail');
  let current = null;
  let active = null;
  let token = 0;

  // ---------- barra de título e janela ----------
  $('#brandMoon').innerHTML = R.moonSvg(18);
  $('#searchIcon').append(icon('search', 16));
  const btns = { min: icon('min', 16), max: icon('max', 14), close: icon('close', 16) };
  for (const b of document.querySelectorAll('[data-win]')) {
    b.append(btns[b.dataset.win]);
    b.addEventListener('click', () => R.host(b.dataset.win === 'min' ? 'min' : b.dataset.win === 'max' ? 'max' : 'close'));
  }
  R.on('maxstate', (m) => {
    const b = $('[data-win=max]');
    b.replaceChildren(icon(m ? 'restore' : 'max', m ? 16 : 14));
    document.body.classList.toggle('maximized', m);
  });
  const tb = $('#titlebar');
  tb.addEventListener('mousedown', (e) => {
    if (e.button !== 0 || e.target.closest('button, .search-pill')) return;
    R.host('drag');
  });
  tb.addEventListener('dblclick', (e) => {
    if (!e.target.closest('button, .search-pill')) R.host('max');
  });
  for (const d of ['N', 'S', 'E', 'W', 'NE', 'NW', 'SE', 'SW']) {
    $('#edges').append(h('i', { class: d.toLowerCase(), onmousedown: (e) => { e.preventDefault(); R.host('resize:' + d); } }));
  }

  // ---------- trilho ----------
  const items = {};
  ORDER.forEach((k) => {
    const v = R.views[k];
    const b = h('button', { class: 'rail-item', 'aria-label': v.label, onclick: () => R.go(k) }, icon(v.icon, 19));
    items[k] = b;
    if (k === 'settings') rail.append(h('i', { class: 'rail-spacer' }));
    rail.append(b);
  });
  const visible = () => [...rail.querySelectorAll('.rail-item')].filter((b) => b.style.display !== 'none').map((b) => Object.keys(items).find((k) => items[k] === b));
  // Ctrl+1..0 = posição no trilho (só as telas visíveis); Ctrl+, = Config
  const numbered = () => visible().filter((k) => k !== 'settings');
  const keyOf = (k) => {
    if (k === 'settings') return 'Ctrl ,';
    const i = numbered().indexOf(k);
    return i >= 0 && i < 10 ? `Ctrl ${(i + 1) % 10}` : '';
  };
  function decorate() {
    let before = null;
    for (const k of visible()) {
      items[k].classList.toggle('gap', before != null && GROUP[k] !== before && k !== 'settings');
      before = GROUP[k];
      const key = keyOf(k);
      items[k].title = key ? `${R.views[k].label} (${key})` : R.views[k].label;
    }
  }
  // trilho do jeito escolhido: ordem e abas ocultas do settings.toml; Bots e Prospecção só quando existem
  const KEY = { wtf: 'wtf', megabrain: 'brain', smith: 'smith', sistemas: 'systems', gpu: 'gpu', bots: 'bots', daily: 'daily', ssh: 'ssh', avisos: 'avisos', calc: 'calc', temas: 'themes', prospeccao: 'prospect', criar: 'studio' };
  R.onSettings = () => {
    const s = R.settings;
    const order = (s.abas_ordem || []).map((k) => KEY[k]).filter(Boolean);
    if (order.length) for (const k of order) rail.insertBefore(items[k], rail.querySelector('.rail-spacer'));
    const off = new Set((s.abas_ocultas || []).map((k) => KEY[k]));
    if (s.bots === false) off.add('bots');
    if (!(s.recursos || []).includes('prospeccao')) off.add('prospect');
    if (!R.hasCustom) off.add('custom');
    for (const [k, b] of Object.entries(items)) b.style.display = off.has(k) ? 'none' : '';
    decorate();
    if (off.has(current) && current !== 'custom') R.go('settings');
  };
  R.onSettings();

  // as abas visíveis, na ordem do trilho, para o pop-up de ajuda
  R.tabList = () => visible().map((k) => ({ view: k, key: keyOf(k), label: R.views[k].label, icon: R.views[k].icon }));

  // ---------- barra de status ----------
  const statusKeys = $('#statusKeys');
  const statusInfo = $('#statusInfo');
  const FIXED = [['Ctrl K', 'buscar'], ['?', 'ajuda']];
  R.on('keys', (list) => {
    statusKeys.replaceChildren(...[...(list || []), ...FIXED].map(([k, what]) => h('span', {}, R.kbd(k), what)));
  });
  const info = { daemon: null, load: null, up: null, ip: null };
  function drawInfo() {
    const d = info.daemon;
    statusInfo.replaceChildren(...[
      d && h('span', {}, h('i', { class: 'dot ' + { online: 'ok', observe: 'warn', offline: 'bad' }[d] }), { online: 'daemon online', observe: 'só observando', offline: 'daemon offline' }[d]),
      info.load && h('span', { class: 'mono' }, 'carga ' + info.load),
      info.up && h('span', {}, 'uptime ' + info.up),
      info.ip && h('span', { class: 'mono' }, info.ip),
    ].filter(Boolean));
  }
  async function pollStatus() {
    const [sys, gpu] = await Promise.all([R.rpc('sysinfo').catch(() => null), R.rpc('gpu').catch(() => null)]);
    if (sys) {
      info.load = (sys.load || []).map((x) => x.toFixed(2)).join(' ');
      info.up = R.fmtUptime(sys.uptime_s);
    }
    info.daemon = gpu && gpu.wsl ? gpu.status : null;
    drawInfo();
  }
  // IP e cidade só se o dashboard (wtf.toml) tiver o painel ipinfo
  async function pollIp() {
    const layout = await R.rpc('home_layout');
    for (const page of layout.pages) {
      const p = page.panels.find((x) => x.kind === 'ipinfo');
      if (!p) continue;
      const r = await R.rpc('home_panel', { page: page.index, index: p.index }, 60000);
      const d = r.data;
      info.ip = !d ? null : d.offline ? 'sem rede' : [d.ip, d.details && d.details.city, d.details && d.details.org && d.details.org.replace(/^AS\d+\s*/, '')].filter(Boolean).join(' · ');
      return drawInfo();
    }
  }

  // ---------- roteador ----------
  R.go = (name) => {
    if (name === 'home') name = 'wtf';
    if (name === current || !R.views[name]) return;
    const my = ++token;
    current = name;
    Object.entries(items).forEach(([k, b]) => {
      b.classList.toggle('active', k === name);
      k === name ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current');
    });
    $('#brandView').textContent = '/ ' + R.views[name].label;
    try { localStorage.setItem('regolith.view', name); } catch (e) {}
    const swap = () => {
      if (my !== token) return;
      if (active && active.destroy) active.destroy();
      view.classList.remove('leaving');
      view.scrollTop = 0;
      R.keys([]);
      active = R.views[name].render();
      view.replaceChildren(active.el);
      if (active.keys) R.keys(active.keys);
      view.classList.remove('entering');
      void view.offsetWidth; // reinicia a animação
      view.classList.add('entering');
    };
    if (active) {
      view.classList.add('leaving');
      setTimeout(swap, 100);
    } else swap();
  };

  // teclado: primeiro os atalhos globais, depois os da tela (cada tela devolve `onKey`, que diz se usou a tecla)
  const TYPING = /^(INPUT|TEXTAREA|SELECT)$/;
  // zoom da janela (Ctrl + / Ctrl -), de 50 % a 200 %, guardado nesta máquina; quem aplica é o webview nativo
  let zoom = 1;
  try { zoom = +localStorage.getItem('regolith.zoom') || 1; } catch (e) {}
  const setZoom = (z, say) => {
    zoom = Math.round(Math.min(2, Math.max(0.5, z)) * 10) / 10;
    try { localStorage.setItem('regolith.zoom', zoom); } catch (e) {}
    R.host('zoom:' + zoom);
    if (say) R.toast(`zoom ${Math.round(zoom * 100)}%`);
  };
  if (zoom !== 1) setZoom(zoom);
  addEventListener('keydown', (e) => {
    if (e.ctrlKey && !e.altKey && ['+', '=', '-', '_'].includes(e.key)) {
      e.preventDefault();
      return setZoom(zoom + (e.key === '-' || e.key === '_' ? -0.1 : 0.1), true);
    }
    if (e.ctrlKey && e.key === ',') {
      e.preventDefault();
      return R.go('settings');
    }
    if (e.ctrlKey && /^[0-9]$/.test(e.key)) {
      e.preventDefault();
      return R.go(numbered()[e.key === '0' ? 9 : +e.key - 1]);
    }
    if (R.help.isOpen()) {
      if (e.key === 'Escape' || e.key === '?') R.help.close();
      return;
    }
    if (R.palette.isOpen() || e.altKey || e.metaKey || e.defaultPrevented) return;
    const t = e.target;
    const typing = (TYPING.test(t.tagName) && t.type !== 'checkbox') || t.isContentEditable;
    if (typing && !e.ctrlKey) return;
    // numa linha focada que não é a selecionada, Enter e espaço primeiro selecionam (nunca agem em outra)
    if ((e.key === 'Enter' || e.key === ' ') && t.classList.contains('lr') && !t.classList.contains('sel') && t.tagName !== 'BUTTON') {
      e.preventDefault();
      return t.click();
    }
    // Enter e espaço num botão (ou caixa) focado são do próprio controle
    if ((e.key === 'Enter' || e.key === ' ') && /^(BUTTON|INPUT|A|SUMMARY)$/.test(t.tagName)) return;
    if (active && active.onKey && active.onKey(e)) return e.preventDefault();
    // `p`: esconde ou mostra a coluna da direita da tela (se a tela não usar a tecla)
    if (e.key === 'p' && !e.ctrlKey) {
      const handle = view.querySelector('.side-handle:not(.left)');
      if (handle) {
        e.preventDefault();
        return handle.toggleSide();
      }
    }
    if (e.key === '?' && !e.ctrlKey) {
      e.preventDefault();
      R.help.toggle();
    }
  });

  // ---------- conexão ----------
  const conn = $('#conn');
  const down = $('#down');
  $('#downIco').append(icon('alert', 30));
  let retry = 0;
  async function connect() {
    try {
      const hello = await R.rpc('hello', {}, 8000);
      conn.className = 'conn on';
      conn.querySelector('span').textContent = `WSL · ${hello.host}`;
      down.classList.remove('on');
      clearTimeout(retry);
      R.resubscribe();
      pollStatus().catch(() => {});
      return true;
    } catch (e) {
      return false;
    }
  }
  R.on('down', (why) => {
    conn.className = 'conn off';
    conn.querySelector('span').textContent = 'WSL offline';
    $('#downMsg').textContent = why ? why : 'O regolith-api parou. Confira se ele está em ~/.local/bin no WSL.';
    down.classList.add('on');
    clearTimeout(retry);
    retry = setTimeout(manualRetry, 7000);
  });
  async function manualRetry() {
    R.host('restart');
    await new Promise((r) => setTimeout(r, 1400));
    if (!(await connect())) retry = setTimeout(manualRetry, 7000);
    else R.loadThemes().catch(() => {});
  }
  $('#downRetry').addEventListener('click', manualRetry);

  // ---------- boot ----------
  // a barra anda sozinha até o teto da etapa e cada etapa concluída sobe o teto: nunca fica parada
  let shown = 4;
  let ceiling = 30;
  let waiting = Date.now();
  const stage = (text, floor, top) => {
    const label = $('#bootStep');
    if (label) label.textContent = text;
    shown = Math.max(shown, floor);
    ceiling = top;
    waiting = Date.now();
  };
  const ticking = setInterval(() => {
    const bar = $('#bootBar');
    if (!bar) return clearInterval(ticking);
    shown += (ceiling - shown) * 0.03;
    bar.style.width = shown + '%';
    // depois de uma atualização o backend recompila antes de responder
    if (ceiling === 70 && Date.now() - waiting > 5000) $('#bootStep').textContent = `compilando o backend (só depois de atualizar) · ${Math.round((Date.now() - waiting) / 1000)}s`;
  }, 150);
  const hideSplash = () => {
    const splash = $('#boot');
    if (!splash || splash.classList.contains('out')) return;
    const bar = $('#bootBar');
    if (bar) bar.style.width = '100%';
    setTimeout(() => splash.classList.add('out'), 250);
    setTimeout(() => splash.remove(), 750);
  };
  // nunca prende a janela: some em 2 min (a recompilação pode passar de 1) ou assim que o backend avisar que caiu
  setTimeout(hideSplash, 120000);
  R.on('down', hideSplash);
  R.palette.init();
  (async () => {
    // a tela inicial é a do settings.toml (guardada em cache para abrir certo antes de o backend responder)
    let start = START[R.settings.inicio] || 'wtf';
    // #tela[/seção][?mode=list|info]: atalhos de linha de comando (`regolith-gui.exe gpu/qwen`)
    const [route, query] = location.hash.slice(1).split('?');
    const [viewName, section] = route.split('/');
    if (R.views[viewName] || viewName === 'home') start = viewName;
    if (section) R.initialSection = section;
    const m = /mode=(list|info)/.exec(query || '');
    if (m) R.mode.set(m[1]);
    R.go(R.views[start] || start === 'home' ? start : 'wtf');
    stage('ligando o WSL', 20, 70);
    // o WSL pode demorar a subir (principalmente depois do Modo Jogo): tenta algumas vezes antes de reclamar
    let up = false;
    for (let i = 0; i < 12 && !(up = await connect()); i++) await new Promise((r) => setTimeout(r, 1200));
    R.host('host');
    // só abre com o tema e as configurações já aplicados
    stage('carregando o tema', 75, 90);
    await R.loadThemes().catch(() => {});
    stage('montando a tela', 90, 98);
    await R.rpc('settings').then((d) => R.applySettings(d.values)).catch(() => {});
    hideSplash();
    R.refreshCustom().catch(() => {});
    R.poll(pollStatus, 15);
    R.poll(pollIp, 600);
  })();
})();
