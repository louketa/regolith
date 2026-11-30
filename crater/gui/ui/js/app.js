// casca: barra de título, trilho lateral, roteador com transições, conexão com o WSL
(() => {
  const { h, icon, $ } = R;
  const ORDER = ['home', 'wtf', 'smith', 'systems', 'gpu', 'bots', 'daily', 'ssh', 'calc', 'themes', 'prospect', 'custom', 'studio', 'settings'];
  // chaves da tela inicial (settings.toml, as mesmas do TUI) -> rota da GUI
  const START = { home: 'home', wtf: 'wtf', smith: 'smith', sistemas: 'systems', gpu: 'gpu', daily: 'daily', ssh: 'ssh', calc: 'calc' };
  const view = $('#view');
  const rail = $('#rail');
  const pill = $('#railPill');
  let current = null;
  let active = null;
  let token = 0;

  // ---------- barra de título e janela ----------
  $('#brandMoon').innerHTML = R.moonSvg(24);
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
    const b = h('button', { class: 'rail-item', title: `${v.label} (${k === 'settings' ? 'Ctrl+,' : 'Ctrl+' + ((ORDER.indexOf(k) + 1) % 10)})`, onclick: () => R.go(k) }, icon(v.icon, 22), h('span', {}, v.label));
    items[k] = b;
    if (k === 'settings') rail.append(h('i', { class: 'rail-spacer' }));
    rail.append(b);
  });
  // trilho do jeito escolhido: ordem e abas ocultas do settings.toml; Bots e Prospecção só quando existem
  const KEY = { home: 'home', wtf: 'wtf', smith: 'smith', sistemas: 'systems', gpu: 'gpu', bots: 'bots', daily: 'daily', ssh: 'ssh', calc: 'calc', temas: 'themes', prospeccao: 'prospect', criar: 'studio' };
  R.onSettings = () => {
    const s = R.settings;
    const order = (s.abas_ordem || []).map((k) => KEY[k]).filter(Boolean);
    if (order.length) for (const k of order) rail.insertBefore(items[k], rail.querySelector('.rail-spacer'));
    const off = new Set((s.abas_ocultas || []).map((k) => KEY[k]));
    if (s.bots === false) off.add('bots');
    if (!(s.recursos || []).includes('prospeccao')) off.add('prospect');
    if (!R.hasCustom) off.add('custom');
    for (const [k, b] of Object.entries(items)) b.style.display = off.has(k) ? 'none' : '';
    if (off.has(current) && current !== 'custom') R.go('settings');
    movePill();
  };
  R.onSettings();

  // as abas visíveis, na ordem do trilho, para o pop-up de ajuda do Início
  R.tabList = () =>
    [...rail.querySelectorAll('.rail-item')]
      .filter((b) => b.style.display !== 'none')
      .map((b) => {
        const view = Object.keys(items).find((k) => items[k] === b);
        const i = ORDER.indexOf(view);
        const key = view === 'settings' ? 'Ctrl ,' : i < 10 ? `Ctrl ${(i + 1) % 10}` : '';
        return { view, key, label: R.views[view].label, icon: R.views[view].icon };
      })
      .filter((t) => t.view !== 'home');

  function movePill() {
    if (!current) return;
    const b = items[current];
    if (!b) return;
    pill.style.opacity = 1;
    pill.style.transform = `translateY(${b.offsetTop}px)`;
  }

  // ---------- roteador ----------
  R.go = (name) => {
    if (name === current || !R.views[name]) return;
    const my = ++token;
    current = name;
    Object.entries(items).forEach(([k, b]) => b.classList.toggle('active', k === name));
    movePill();
    try { localStorage.setItem('regolith.view', name); } catch (e) {}
    const swap = () => {
      if (my !== token) return;
      if (active && active.destroy) active.destroy();
      view.classList.remove('leaving');
      view.scrollTop = 0;
      active = R.views[name].render();
      view.replaceChildren(active.el);
      view.classList.remove('entering');
      void view.offsetWidth; // reinicia a animação
      view.classList.add('entering');
    };
    if (active) {
      view.classList.add('leaving');
      setTimeout(swap, 140);
    } else swap();
  };

  addEventListener('keydown', (e) => {
    if (e.ctrlKey && e.key === ',') {
      e.preventDefault();
      R.go('settings');
    } else if (e.ctrlKey && /^[0-9]$/.test(e.key)) {
      e.preventDefault();
      R.go(ORDER[e.key === '0' ? 9 : +e.key - 1]);
    }
  });
  addEventListener('resize', movePill);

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
    let start = START[R.settings.inicio] || 'home';
    // #tela[/seção][?mode=list|info]: atalhos de linha de comando (`regolith-gui.exe gpu/qwen`)
    const [route, query] = location.hash.slice(1).split('?');
    const [viewName, section] = route.split('/');
    if (R.views[viewName]) start = viewName;
    if (section) R.initialSection = section;
    const m = /mode=(list|info)/.exec(query || '');
    if (m) R.mode.set(m[1]);
    R.go(R.views[start] ? start : 'home');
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
  })();
})();
