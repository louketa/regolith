// TEMAS: as mesmas paletas do `theme`; passar o mouse mostra o tema ao vivo, clicar aplica de verdade (WezTerm, tmux, nvim...)
(() => {
  const { h, icon } = R;

  R.views.themes = {
    label: 'Temas',
    icon: 'palette',
    render() {
      let filter = 'all';
      let query = '';
      let hovering = null;

      const grid = h('div', { class: 'themes' });
      const count = h('p', {}, ' ');
      const search = h('input', { placeholder: 'Filtrar paletas…', oninput: (e) => { query = e.target.value.toLowerCase(); draw(); } });
      const pill = h('i', { class: 'seg-pill' });
      const btns = [['all', 'Todos'], ['dark', 'Escuros'], ['light', 'Claros']].map(([k, t]) =>
        h('button', { class: k === 'all' ? 'on' : '', 'data-k': k, onclick: () => { filter = k; btns.forEach((b) => b.classList.toggle('on', b.dataset.k === k)); movePill(); draw(); } }, t));
      const seg = h('div', { class: 'seg' }, pill, btns);
      function movePill() {
        const b = btns.find((x) => x.classList.contains('on'));
        if (!b) return;
        pill.style.width = b.offsetWidth + 'px';
        pill.style.transform = `translateX(${b.offsetLeft - 4}px)`;
      }

      const mock = (t) => {
        const c = t.colors;
        return h('div', { class: 'mock', style: { background: c.bg } },
          h('div', { class: 'mk-title', style: { background: c.bg_deep } }, [c.red, c.yellow, c.green].map((x) => h('i', { style: { background: x } }))),
          h('div', { class: 'mk-rail', style: { background: c.bg_alt } }, [c.accent2, c.dim, c.dim, c.dim].map((x) => h('i', { style: { background: x } }))),
          h('div', { class: 'mk-body', style: { background: c.bg_alt } },
            h('i', { style: { background: c.accent1 } }), h('i', { style: { background: c.sel } }),
            h('i', { style: { background: c.line } }), h('i', { style: { background: c.accent2 } })));
      };

      // modo Lista: uma linha por paleta (mesma prévia ao passar o mouse e mesmo clique)
      function lrow(t) {
        const c = t.colors;
        const cur = t.name === R.themeName;
        return h('div', {
          class: 'lrow hoverable' + (cur ? ' current' : ''),
          onmouseenter: () => { if (t.name !== R.themeName) R.applyTheme(t, false); },
          onmouseleave: () => { const now = R.currentTheme(); if (now) R.applyTheme(now, false); },
          onclick: (e) => R.setTheme(t.name, { x: e.clientX, y: e.clientY }),
        }, h('b', { class: 'l-main' }, t.label), h('span', { class: 'l-sub' }, t.kind === 'light' ? 'claro' : 'escuro'),
          h('div', { class: 'sw wide' }, [c.bg, c.bg_alt, c.accent1, c.accent2, c.green, c.yellow, c.blue, c.fg].map((x) => h('i', { style: { background: x } }))),
          cur ? h('span', { class: 'chip ok' }, 'ativo') : h('span'));
      }

      function card(t) {
        const c = t.colors;
        const cur = t.name === R.themeName;
        const el = h('button', {
          class: 'card theme hover' + (cur ? ' current' : ''),
          onmouseenter: () => {
            hovering = t;
            if (t.name !== R.themeName) R.applyTheme(t, false); // prévia ao vivo, sem gravar
          },
          onmouseleave: () => {
            hovering = null;
            const now = R.currentTheme();
            if (now) R.applyTheme(now, false);
          },
          onclick: (e) => {
            hovering = null;
            R.setTheme(t.name, { x: e.clientX, y: e.clientY });
          },
        },
          mock(t),
          h('div', { class: 'info' }, h('b', {}, t.label), h('div', { class: 'sw' }, [c.accent1, c.accent2, c.yellow, c.blue].map((x) => h('i', { style: { background: x } })))),
          h('div', { class: 'tick', html: R.iconSvg('check', 14) }));
        return el;
      }

      let mode = R.mode.get();
      function draw() {
        const list = R.themes.filter((t) => (filter === 'all' || t.kind === filter) && (!query || (t.label + t.name).toLowerCase().includes(query)));
        count.textContent = `${list.length} de ${R.themes.length} paletas · ativa: ${R.currentTheme()?.label || '—'}`;
        grid.className = mode === 'list' ? 'llist' : 'themes';
        grid.replaceChildren(...list.map(mode === 'list' ? lrow : card));
        R.stagger(grid, 14);
        grid.querySelectorAll('.rise').forEach((c, i) => (c.style.animationDelay = Math.min(i, 24) * 22 + 'ms'));
      }

      const refreshCurrent = () => {
        count.textContent = `${R.themes.length} paletas · ativa: ${R.currentTheme()?.label || '—'}`;
        grid.querySelectorAll('.theme').forEach((el, i) => {});
        draw();
      };
      const off = R.on('theme', refreshCurrent);

      const head = h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Temas'), count), h('div', { class: 'grow' }));
      const modeSeg = R.mode.seg((k) => { mode = k; draw(); });
      const bar = h('div', { class: 'toolbar rise', style: { animationDelay: '60ms' } }, h('div', { class: 'field' }, icon('search', 16), search), seg, h('div', { style: { flex: 1 } }), modeSeg.el);
      const el = h('div', {}, head, bar, grid);

      (async () => {
        if (!R.themes.length) await R.loadThemes().catch((e) => R.toast(e.message, 'err'));
        draw();
        movePill();
      })();
      requestAnimationFrame(movePill);

      return {
        el,
        destroy: () => {
          off();
          const now = R.currentTheme();
          if (now) R.applyTheme(now, false);
        },
      };
    },
  };
})();
