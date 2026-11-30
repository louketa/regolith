// TEMAS: as mesmas paletas do `theme`; passar o mouse mostra o tema ao vivo, clicar aplica de verdade (WezTerm, tmux,
// nvim...). Esc volta ao tema de antes do primeiro clique, até confirmar com Enter ou sair da tela.
(() => {
  const { h } = R;

  R.views.themes = {
    label: 'Temas',
    icon: 'palette',
    render() {
      let filter = 'all';
      let query = '';
      let before = null; // tema a que o Esc volta

      const grid = h('div', { class: 'grid grid-cols-5 gap-3 max-[1180px]:grid-cols-4 min-[1900px]:grid-cols-7 min-[2300px]:grid-cols-8' });
      const search = R.search('Filtrar paletas', (v) => { query = v; draw(); }, '240px');
      const seg = R.seg([['all', 'Todos'], ['dark', 'Escuros'], ['light', 'Claros']], 'all', (k) => { filter = k; draw(); });
      const head = R.head('Temas', '', search.el, seg.el);
      const el = h('div', { class: 'screen' }, head.el, grid);

      // miniatura do próprio app com as cores da paleta
      const preview = (c) => {
        const block = (color, cls) => h('div', { class: cls, style: { background: color } });
        return h('div', { class: 'flex h-[84px] overflow-hidden rounded-ctl border border-line', style: { background: c.bg } },
          block(c.bg_alt, 'w-4'),
          h('div', { class: 'flex flex-1 flex-col gap-1.5 px-2.5 py-2' },
            block(c.fg, 'h-1.5 w-[46%] rounded-full'),
            h('div', { class: 'flex gap-1.5' }, block(c.bg_alt, 'h-[18px] flex-1 rounded'), block(c.bg_alt, 'h-[18px] flex-1 rounded')),
            h('div', { class: 'flex items-center gap-1.5' }, block(c.accent2, 'h-2 w-[34px] rounded-full'), block(c.yellow, 'h-2 w-[22px] rounded-full'), block(c.accent1, 'h-2 w-7 rounded-full'))));
      };

      function card(t) {
        const c = t.colors;
        const cur = t.name === R.themeName;
        return h('button', {
          class: 'card flex flex-col gap-2.5 !p-2.5 text-left' + (cur ? ' !border-accent shadow-[0_0_0_1px_var(--accent)]' : ''),
          'aria-pressed': cur ? 'true' : 'false',
          'data-theme': t.name,
          // prévia ao vivo, sem gravar
          onmouseenter: () => { if (t.name !== R.themeName) R.applyTheme(t, false); },
          onmouseleave: restore,
          onclick: (e) => {
            if (t.name === R.themeName) return;
            before = before || R.themeName;
            R.setTheme(t.name, { x: e.clientX, y: e.clientY });
          },
        },
          preview(c),
          h('div', { class: 'flex items-center justify-between gap-2' }, h('b', { class: 'cut text-[12.5px]' }, t.label),
            cur ? R.chip('ativo', 'acc', { class: 'chip acc !h-[18px]' }) : R.chip(t.kind === 'light' ? 'claro' : 'escuro', '', { class: 'chip !h-[18px]' })),
          h('div', { class: 'flex gap-1', 'aria-hidden': 'true' }, [c.bg, c.accent1, c.accent2, c.green, c.yellow, c.blue, c.fg].map((x) => h('span', { class: 'size-4 rounded-full border border-line', style: { background: x } }))));
      }

      function restore() {
        const now = R.currentTheme();
        if (now) R.applyTheme(now, false);
      }

      function draw() {
        const list = R.themes.filter((t) => (filter === 'all' || t.kind === filter) && (!query || (t.label + t.name).toLowerCase().includes(query)));
        const count = (k) => R.themes.filter((t) => t.kind === k).length;
        seg.label('all', `Todos ${R.themes.length}`);
        seg.label('dark', `Escuros ${count('dark')}`);
        seg.label('light', `Claros ${count('light')}`);
        head.sub.replaceChildren(`${R.themes.length} paletas · ativa: `, h('b', { class: 'text-fg' }, R.currentTheme()?.label || '—'), ' · clique aplica na hora, ', R.kbd('Esc'), ' desfaz');
        const focused = document.activeElement?.dataset?.theme;
        grid.replaceChildren(...(list.length ? list.map(card) : [h('div', { class: 'empty col-span-full' }, 'Nenhuma paleta com esse filtro.')]));
        if (focused) grid.querySelector(`[data-theme="${focused}"]`)?.focus();
      }

      const off = R.on('theme', draw);
      (async () => {
        if (!R.themes.length) await R.loadThemes().catch((e) => R.toast(e.message, 'err'));
        draw();
      })();

      return {
        el,
        keys: [['/', 'filtrar'], ['Enter', 'confirmar'], ['Esc', 'desfazer']],
        onKey: (e) => {
          if (e.ctrlKey) return false;
          if (e.key === '/') search.input.focus();
          else if (e.key === 'Escape' && before) {
            const back = before;
            before = null;
            R.setTheme(back);
          } else if (e.key === 'Enter' && before) {
            before = null;
            R.toast(`Ficou ${R.currentTheme()?.label}`, 'ok');
          } else return false;
          return true;
        },
        destroy: () => {
          off();
          restore();
        },
      };
    },
  };
})();
