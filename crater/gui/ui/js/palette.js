// paleta de comandos (Ctrl+K ou /): ir para uma tela, trocar de tema, iniciar/parar sistema, modos da GPU
(() => {
  const { h, icon } = R;
  let items = [];
  let shown = [];
  let sel = 0;
  let open = false;

  const wrap = () => R.$('#paletteWrap');
  const input = h('input', { placeholder: 'Digite um comando, tema ou sistema…', spellcheck: 'false', oninput: () => { sel = 0; render(); }, onkeydown: key });
  const list = h('div', { class: 'pal-list' });
  const box = h('div', { class: 'pal' }, h('div', { class: 'pal-input' }, icon('search', 20), input), list);

  function build() {
    const out = [];
    for (const [k, v] of Object.entries(R.views)) out.push({ ico: v.icon, label: `Ir para ${v.label}`, hint: 'tela', run: () => R.go(k) });
    for (const t of R.themes) out.push({ ico: 'palette', label: `Tema: ${t.label}`, hint: t.kind === 'light' ? 'claro' : 'escuro', run: () => R.setTheme(t.name) });
    for (const s of R.last.systems || []) {
      if (s.read_only) continue;
      const up = s.state === 'running' || s.state === 'starting';
      out.push({
        ico: up ? 'stop' : 'play',
        label: `${up ? 'Parar' : 'Iniciar'} ${s.name}`,
        hint: s.project,
        run: () => R.rpc(up ? 'system_stop' : 'system_start', { project: s.project, id: s.id }).then(() => R.toast(`${s.name}: ${up ? 'parando…' : 'iniciando…'}`)).catch((e) => R.toast(e.message, 'err')),
      });
    }
    out.push({ ico: 'moon', label: 'GPU: modo Economia', hint: 'mem 810', run: () => R.rpc('gpu_mode', { mem: 810 }).then(() => R.toast('Economia: pedido enviado')).catch((e) => R.toast(e.message, 'err')) });
    out.push({ ico: 'bolt', label: 'GPU: modo Desempenho', hint: 'mem 9501', run: () => R.rpc('gpu_mode', { mem: 9501 }).then(() => R.toast('Desempenho: pedido enviado')).catch((e) => R.toast(e.message, 'err')) });
    return out;
  }

  // casamento por subsequência: "tgrv" acha "Tema: Gruvbox"
  function score(text, q) {
    if (!q) return 1;
    const t = text.toLowerCase();
    let i = 0;
    let s = 0;
    let streak = 0;
    for (const ch of q) {
      const at = t.indexOf(ch, i);
      if (at < 0) return 0;
      streak = at === i ? streak + 1 : 0;
      s += 1 + streak * 2 - (at - i) * 0.1;
      i = at + 1;
    }
    return s;
  }

  function render() {
    const q = input.value.toLowerCase().replace(/\s+/g, '');
    shown = items.map((it) => ({ it, s: score(it.label, q) })).filter((x) => x.s > 0).sort((a, b) => b.s - a.s).slice(0, 40).map((x) => x.it);
    sel = Math.min(sel, Math.max(0, shown.length - 1));
    list.replaceChildren(
      ...(shown.length
        ? shown.map((it, i) => h('div', { class: 'pal-item' + (i === sel ? ' sel' : ''), onclick: () => run(it), onmousemove: () => { if (sel !== i) { sel = i; mark(); } } }, icon(it.ico, 18), h('span', {}, it.label), h('small', {}, it.hint)))
        : [h('div', { class: 'pal-none' }, 'Nada encontrado')]));
  }
  function mark() {
    [...list.children].forEach((c, i) => c.classList.toggle('sel', i === sel));
    list.children[sel]?.scrollIntoView({ block: 'nearest' });
  }
  function run(it) {
    close();
    it.run();
  }
  function key(e) {
    if (e.key === 'ArrowDown') { sel = Math.min(sel + 1, shown.length - 1); mark(); e.preventDefault(); }
    else if (e.key === 'ArrowUp') { sel = Math.max(sel - 1, 0); mark(); e.preventDefault(); }
    else if (e.key === 'Enter' && shown[sel]) run(shown[sel]);
    else if (e.key === 'Escape') close();
  }
  function show() {
    if (!R.themes.length) R.loadThemes().then(() => open && ((items = build()), render())).catch(() => {});
    items = build();
    input.value = '';
    sel = 0;
    render();
    open = true;
    wrap().classList.add('on');
    setTimeout(() => input.focus(), 30);
  }
  function close() {
    open = false;
    wrap().classList.remove('on');
    input.blur();
  }

  R.palette = {
    isOpen: () => open,
    init() {
      wrap().append(box);
      wrap().addEventListener('mousedown', (e) => e.target === wrap() && close());
      R.$('#searchPill').addEventListener('click', show);
      addEventListener('keydown', (e) => {
        if ((e.ctrlKey && e.key.toLowerCase() === 'k') || (e.key === '/' && !open && !e.defaultPrevented && !/INPUT|TEXTAREA/.test(document.activeElement.tagName))) {
          e.preventDefault();
          open ? close() : show();
        } else if (e.key === 'Escape' && open) close();
      });
    },
  };
})();
