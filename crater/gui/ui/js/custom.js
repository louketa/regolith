// MINHAS ABAS: as telas criadas pelo usuário (`tabs/*.toml`: um comando vira lista, tabela ou texto, com ações).
// Tabela com coluna "estado" vira painel de checagens; com `output` no manifesto, a linha escolhida mostra a saída.
(() => {
  const { h, icon } = R;
  let chosen = null;

  // o item do trilho só aparece quando existe alguma
  R.refreshCustom = () => R.rpc('dyn_list').then((list) => {
    R.hasCustom = list.length > 0;
    if (R.onSettings) R.onSettings();
    return list;
  });

  const toneOf = (state) => (/^(ok|up|running|passou|done)\b/i.test(state) ? 'ok' : /falh|erro|fail|down|exit/i.test(state) ? 'bad' : /rodando|fila|interrompido|start/i.test(state) ? 'warn' : '');
  const MARK = { ok: 'check', bad: 'close', warn: 'clock', '': 'min' };
  const ERRORS = /\b(error|erro|fail(ed)?|falh\w*|panic\w*)\b/i;
  const seconds = (t) => parseFloat(String(t || '').replace(',', '.')) || 0;
  // "29/11 23:45" -> número comparável (a fonte não manda o ano: dezembro conta antes de janeiro)
  const stamp = (t) => {
    const m = /^(\d\d)\/(\d\d) (\d\d):(\d\d)/.exec(t || '');
    if (!m) return 0;
    const month = (+m[2] - new Date().getMonth() + 11) % 12;
    return month * 1e6 + +m[1] * 1e4 + +m[3] * 100 + +m[4];
  };

  R.views.custom = {
    label: 'Minhas',
    icon: 'list',
    render() {
      let tabs = [];
      let tab = null;
      let out = { columns: [], rows: [] };
      let selected = 0;
      let timer = 0;
      let token = 0;
      let outputKey = '';
      let full = false;
      let lines = [];
      let fresh = true; // aba recém-aberta: o cursor começa na primeira falha

      const segHost = h('div');
      const actionsHost = h('div', { class: 'flex items-center gap-2.5' });
      const head = R.head('Minhas abas', '', segHost, actionsHost);
      const tiles = [R.stat({ label: 'Checagens' }), R.stat({ label: 'Passando' }), R.stat({ label: 'Tempo total' }), R.stat({ label: 'Última execução' })];
      const tileRow = h('div', { class: 'tiles' }, tiles.map((t) => t.el));
      const body = h('div', { class: 'scroll fill' });
      const main = h('section', { class: 'card flush md-main self-start max-h-full' }, body);
      const state = h('span', { class: 'chip' });
      const fullBtn = h('button', { class: 'chip', onclick: () => { full = !full; drawOutput(); } }, 'saída completa');
      const term = R.term('Saída', fullBtn, state);
      const side = h('aside', { class: 'card flush md-side !w-[40%] min-w-[360px]' }, term.el);
      const el = h('div', { class: 'screen fit' }, head.el, tileRow, h('div', { class: 'md' }, main, R.sideHandle(side, 'custom.lado', 'saída', false, 'ações'), side));

      const col = (name) => out.columns.findIndex((c) => c.toLowerCase() === name);
      const checks = () => tab && tab.view !== 'text' && col('estado') >= 0;
      const cell = (r, name) => r.cells[col(name)] || '';
      const row = () => out.rows[selected] || null;

      async function fetchRows() {
        const my = ++token;
        clearTimeout(timer);
        if (!tab || tab.broken) return;
        try {
          const next = await R.rpc('dyn_fetch', { tab: tab.id }, 20000);
          if (my !== token) return;
          out = next;
          draw();
        } catch (e) {
          if (my !== token) return;
          body.replaceChildren(h('div', { class: 'err p-3.5' }, e.message));
        }
        if (tab.refresh > 0) timer = setTimeout(() => (R.paused() ? (timer = setTimeout(fetchRows, 3000)) : fetchRows()), tab.refresh * 1000);
      }

      async function fetchOutput() {
        const r = row();
        if (!tab || !tab.output || !r) return;
        const key = tab.id + '\u0000' + r.raw;
        const running = checks() && toneOf(cell(r, 'estado')) === 'warn';
        if (key === outputKey && !running) return;
        outputKey = key;
        try {
          const text = await R.rpc('dyn_output', { tab: tab.id, row: r }, 20000);
          if (key !== outputKey) return;
          lines = text ? text.split('\n') : [];
        } catch (e) {
          lines = [e.message];
        }
        drawOutput();
      }

      // erros primeiro, o resto recolhido
      function drawOutput() {
        const bad = lines.filter((l) => ERRORS.test(l));
        const failing = checks() && row() && toneOf(cell(row(), 'estado')) === 'bad';
        const only = !full && failing && bad.length > 0;
        const shown = only ? [...bad.slice(0, 60), `… ${lines.length} linhas no total (saída completa)`] : full ? lines : lines.slice(-60);
        fullBtn.style.display = lines.length > shown.length || only || full ? '' : 'none';
        fullBtn.className = 'chip' + (full ? ' acc' : '');
        term.set(shown);
      }

      function select(i) {
        selected = Math.max(0, Math.min(out.rows.length - 1, i));
        full = false;
        draw();
        body.querySelector('.lr.sel')?.scrollIntoView({ block: 'nearest' });
      }

      async function run(a, button) {
        if (a.confirm && button && button.dataset.armed !== '1') {
          const label = button.innerHTML;
          button.dataset.armed = '1';
          button.textContent = 'Confirmar: ' + a.label;
          setTimeout(() => { button.dataset.armed = ''; button.innerHTML = label; }, 3000);
          return;
        }
        if (a.confirm && !button && !confirm(a.label + '?')) return;
        try {
          R.toast(await R.rpc('dyn_action', { tab: tab.id, key: a.key, row: row() }, 20000), 'ok');
          outputKey = '';
          fetchRows();
        } catch (e) { R.toast(e.message, 'err'); }
      }

      function drawChecks() {
        const rows = out.rows;
        const times = rows.map((r) => seconds(cell(r, 'tempo')));
        const max = Math.max(...times, 1);
        const tones = rows.map((r) => toneOf(cell(r, 'estado')));
        const ok = tones.filter((t) => t === 'ok').length;
        const failed = tones.filter((t) => t === 'bad').length;
        const when = rows.map((r) => cell(r, 'quando')).sort((a, b) => stamp(b) - stamp(a))[0] || '';
        tiles[0].set(rows.length, '');
        tiles[1].set(ok, `ok · ${failed} ${failed === 1 ? 'falha' : 'falhas'}`, failed ? 't-warn' : 't-ok');
        tiles[2].set(Math.round(times.reduce((a, b) => a + b, 0)) + 's', '');
        tiles[3].set(when ? when.split(' ')[0] : '—', when.split(' ')[1] || '');

        const GRID = ' !grid grid-cols-[24px_minmax(0,1fr)_100px_minmax(0,1.2fr)_30px] !gap-3.5';
        const per = (tab.actions || []).find((a) => a.row);
        const line = (r, i) => {
          const tone = tones[i];
          const st = cell(r, 'estado');
          return h('div', { class: 'lr tall click !min-h-[50px]' + GRID + (i === selected ? ' sel' : ''), tabindex: '0', onclick: () => select(i), title: cell(r, 'detalhe') },
            h('span', { class: `chip !h-5 !w-5 !rounded-full !px-0 ${tone}`, title: st, 'aria-label': st, role: 'img' }, icon(MARK[tone], 12)),
            h('div', { class: 'main' }, h('b', {}, r.cells[0]), tone !== 'ok' && h('div', { class: 'sub t-' + (tone || 'dim') }, st + (cell(r, 'detalhe') ? ' · ' + cell(r, 'detalhe') : ''))),
            h('span', { class: 'mono text-[11.5px] text-dim' }, cell(r, 'quando')),
            h('div', { class: 'flex items-center gap-2.5' },
              h('div', { class: 'bar grow' }, h('i', { style: { width: (cell(r, 'tempo') ? Math.max(2, (times[i] / max) * 100) : 0) + '%', background: tone === 'bad' ? 'var(--red)' : 'var(--accent)' } })),
              h('span', { class: 'mono w-9 text-right' }, cell(r, 'tempo'))),
            per ? R.iconBtn('play', `Rodar ${r.cells[0]}`, (e) => { e.stopPropagation(); selected = i; outputKey = ''; run(per); }, { small: true }) : h('span'));
        };
        return [h('div', { class: 'lr !border-t-0 bg-tint' + GRID }, h('span'), h('span', { class: 'lbl' }, out.columns[0]), h('span', { class: 'lbl' }, 'Quando'), h('span', { class: 'lbl' }, 'Tempo'), h('span')), ...rows.map(line)];
      }

      function drawTable() {
        const columns = out.columns.length ? out.columns : [''];
        const grid = { style: { display: 'grid', gridTemplateColumns: `repeat(${columns.length}, minmax(0, 1fr))` } };
        return [
          out.columns.length > 0 && h('div', { class: 'lr !border-t-0 bg-tint', ...grid }, columns.map((c) => h('span', { class: 'lbl' }, c))),
          ...out.rows.map((r, i) => h('div', { class: 'lr click' + (i === selected ? ' sel' : ''), tabindex: '0', onclick: () => select(i), ...grid }, r.cells.map((c) => h('span', { class: 'cut', title: c }, c)))),
        ].filter(Boolean);
      }

      function draw() {
        const isChecks = checks();
        tileRow.style.display = isChecks ? '' : 'none';
        side.style.display = tab.output ? '' : 'none';
        main.className = 'card flush md-main' + (tab.view === 'text' ? '' : ' self-start max-h-full');
        if (tab.view === 'text') {
          body.replaceChildren(h('pre', { class: 'select-text whitespace-pre-wrap p-3.5 font-mono text-[11.5px]/[1.7]' }, out.text || '(sem saída)'));
          return;
        }
        if (!out.rows.length) { body.replaceChildren(h('div', { class: 'empty' }, 'Nada por aqui')); return; }
        if (fresh && isChecks) selected = Math.max(0, out.rows.findIndex((r) => toneOf(cell(r, 'estado')) === 'bad'));
        fresh = false;
        if (selected >= out.rows.length) selected = 0;
        const keep = body.scrollTop;
        body.replaceChildren(...(isChecks ? drawChecks() : drawTable()));
        body.scrollTop = keep;
        const r = row();
        if (tab.output && r) {
          term.title('Saída · ' + r.cells[0]);
          const st = isChecks ? cell(r, 'estado') : '';
          state.textContent = st + (isChecks && cell(r, 'tempo') ? ' · ' + cell(r, 'tempo') : '');
          state.className = 'chip ' + toneOf(st);
          state.style.display = st ? '' : 'none';
          fetchOutput();
        }
      }

      function pick(id) {
        tab = tabs.find((t) => t.id === id);
        chosen = id;
        selected = 0;
        fresh = true;
        outputKey = '';
        lines = [];
        full = false;
        out = { columns: [], rows: [] };
        head.sub.textContent = tab.description || 'escolha uma linha antes de usar uma ação';
        const actions = tab.actions || [];
        const main_ = actions.find((a) => !a.row);
        const button = (a) => R.btn(a.label, (e) => run(a, e.currentTarget), { kbd: a.key, tone: a === main_ ? 'primary' : '' });
        actionsHost.replaceChildren(R.btn('Atualizar', () => { outputKey = ''; fetchRows(); }, { icon: 'refresh' }), ...actions.filter((a) => a !== main_).map(button), ...(main_ ? [button(main_)] : []));
        R.keys([...actions.map((a) => [a.key, a.label.toLowerCase()]), ['↑↓', 'escolher'], ...(tab.output ? [['p', 'painel']] : [])]);
        tileRow.style.display = 'none';
        side.style.display = 'none';
        term.set([], 'lendo…');
        body.replaceChildren(tab.broken ? h('div', { class: 'err p-3.5' }, tab.broken) : h('div', { class: 'px-3.5 py-2' }, R.skeleton()));
        fetchRows();
      }

      R.refreshCustom().then((list) => {
        tabs = list;
        if (!list.length) {
          tileRow.style.display = side.style.display = 'none';
          body.replaceChildren(h('div', { class: 'empty' }, 'Nenhuma aba criada. Use Criar › Abas novas.'));
          return;
        }
        const first = list.some((t) => t.id === chosen) ? chosen : list[0].id;
        segHost.replaceChildren(R.seg(list.map((t) => [t.id, t.name]), first, pick).el);
        pick(first);
      }).catch((e) => R.toast(e.message, 'err'));

      return {
        el,
        onKey: (e) => {
          if (e.ctrlKey || !tab) return false;
          const action = (tab.actions || []).find((a) => a.key === e.key);
          if (action) run(action);
          else if (e.key === 'ArrowDown' || e.key === 'j') select(selected + 1);
          else if (e.key === 'ArrowUp' || e.key === 'k') select(selected - 1);
          else if (e.key === 'r') { outputKey = ''; fetchRows(); }
          else return false;
          return true;
        },
        destroy: () => { token++; clearTimeout(timer); },
      };
    },
  };
})();
