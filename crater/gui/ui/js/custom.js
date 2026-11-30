// MINHAS ABAS: as telas criadas pelo usuário (`tabs/*.toml`: um comando vira lista, tabela ou texto, com ações).
(() => {
  const { h, icon } = R;
  let chosen = null;

  // o item do trilho só aparece quando existe alguma
  R.refreshCustom = () => R.rpc('dyn_list').then((list) => {
    R.hasCustom = list.length > 0;
    if (R.onSettings) R.onSettings();
    return list;
  });

  R.views.custom = {
    label: 'Minhas',
    icon: 'list',
    render() {
      let tabs = [];
      let tab = null;
      let rows = [];
      let selected = -1;
      let timer = 0;
      let token = 0;

      const seg = h('div');
      const bar = h('div', { class: 'my-3 flex flex-wrap gap-2' });
      const body = h('div', { class: 'card overflow-auto p-3.5' });
      const sub = h('p', {}, ' ');
      const root = h('div', {}, h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Minhas abas'), sub)), seg, bar, body);

      async function fetchRows() {
        const my = ++token;
        clearTimeout(timer);
        if (!tab || tab.broken) return;
        try {
          const out = await R.rpc('dyn_fetch', { tab: tab.id }, 20000);
          if (my !== token) return;
          draw(out);
        } catch (e) {
          if (my !== token) return;
          body.replaceChildren(h('div', { class: 'err' }, e.message));
        }
        if (tab.refresh > 0) timer = setTimeout(() => (R.paused() ? (timer = setTimeout(fetchRows, 3000)) : fetchRows()), tab.refresh * 1000);
      }

      function draw(out) {
        rows = out.rows;
        if (selected >= rows.length) selected = -1;
        if (tab.view === 'text') { body.replaceChildren(h('pre', { class: 'select-text whitespace-pre-wrap font-mono text-xs/[1.55]' }, out.text || '(sem saída)')); return; }
        if (!rows.length) { body.replaceChildren(h('div', { class: 'empty' }, 'Nada por aqui')); return; }
        const CELL = 'border-b border-stroke px-2.5 py-[7px] text-left';
        const line = (r, i) => h('tr', { class: i === selected ? 'bg-accent2/18' : '', onclick: () => { selected = i; draw(out); } }, r.cells.map((c) => h('td', { class: CELL }, c)));
        body.replaceChildren(h('table', { class: 'w-full border-collapse' },
          out.columns.length > 0 && h('thead', {}, h('tr', {}, out.columns.map((c) => h('th', { class: CELL }, c)))),
          h('tbody', {}, rows.map(line))));
      }

      async function run(a, button) {
        if (a.confirm && button.dataset.armed !== '1') {
          button.dataset.armed = '1';
          button.textContent = 'Confirmar: ' + a.label;
          setTimeout(() => { button.dataset.armed = ''; button.textContent = a.label; }, 3000);
          return;
        }
        button.dataset.armed = '';
        button.textContent = a.label;
        try {
          R.toast(await R.rpc('dyn_action', { tab: tab.id, key: a.key, row: rows[selected] || null }, 20000), 'ok');
          fetchRows();
        } catch (e) { R.toast(e.message, 'err'); }
      }

      function pick(id) {
        tab = tabs.find((t) => t.id === id);
        chosen = id;
        selected = -1;
        sub.textContent = tab.description || 'clique numa linha antes de usar uma ação';
        bar.replaceChildren(
          h('button', { class: 'btn sm', onclick: fetchRows }, 'Atualizar'),
          ...(tab.actions || []).map((a) => h('button', { class: 'btn sm primary', onclick: (e) => run(a, e.currentTarget) }, a.label)));
        body.replaceChildren(tab.broken ? h('div', { class: 'err' }, tab.broken) : h('div', { class: 'empty' }, 'carregando…'));
        fetchRows();
      }

      R.refreshCustom().then((list) => {
        tabs = list;
        if (!list.length) { body.replaceChildren(h('div', { class: 'empty' }, 'Nenhuma aba criada. Use Criar › Abas novas.')); return; }
        const first = list.some((t) => t.id === chosen) ? chosen : list[0].id;
        seg.replaceChildren(R.seg(list.map((t) => [t.id, t.name]), first, pick).el);
        pick(first);
      }).catch((e) => R.toast(e.message, 'err'));

      return { el: root, destroy: () => { token++; clearTimeout(timer); } };
    },
  };
})();
