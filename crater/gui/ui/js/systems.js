// SISTEMAS: projetos do `~/.config/regolith/projects` (mesmo registro do TUI). Lista agrupada à esquerda; o selecionado,
// com os logs ao vivo, no painel da direita.
(() => {
  const { h, icon } = R;

  const LABEL = { running: 'no ar', starting: 'subindo', partial: 'parcial', stopped: 'parado', unreachable: 'inalcançável' };
  const TONE = { running: 'ok', starting: 'warn', partial: 'warn', stopped: '', unreachable: 'bad' };
  const isUp = (s) => s.state === 'running' || s.state === 'starting' || s.state === 'partial';
  const VERB = { start: 'Iniciar', stop: 'Parar', restart: 'Reiniciar' };
  const keyOf = (s) => s.project + '/' + s.id;
  const folded = new Set();
  let selected = null;
  let tab = null;

  R.views.systems = {
    label: 'Sistemas',
    icon: 'server',
    render() {
      // abas = grupos do `grupos.toml`/modos (os mesmos do TUI); cada sistema chega com o índice do seu
      let groups = ['Produção', 'Local'];
      let confirms = [true, false]; // modos com `confirmar` pedem um ok antes de agir
      let list = [];
      let query = '';
      let logTimer = 0;
      let logRun = 0; // só um ciclo de leitura por vez
      let rows = [];
      let alive = true;
      const busy = new Set();

      const segHost = h('div');
      let seg = null;
      function buildSeg() {
        seg = R.seg(groups.map((name, i) => [String(i), name]), String(tab), (k) => { tab = +k; draw(); });
        segHost.replaceChildren(seg.el);
      }
      const search = R.search('Filtrar sistemas', (v) => { query = v; draw(); });
      const edit = (id) => { R.studioOpen = { kind: 'sistemas', id }; R.go('studio'); };
      const head = R.head('Sistemas', '', search.el, segHost, R.btn('Novo sistema', () => edit(''), { icon: 'create' }));

      const listEl = h('div', { class: 'scroll min-h-0', role: 'list' });
      const main = h('section', { class: 'card flush md-main self-start max-h-full' }, listEl);

      // painel do selecionado
      const stateChip = h('span');
      const name = h('div', { class: 'text-[17px] font-semibold' });
      const desc = h('div', { class: 'text-subtle' });
      const url = h('button', { class: 'cut mono mt-0.5 w-full text-left text-info', onclick: () => cur() && cur().url && R.open(cur().url) });
      const place = h('div', { class: 'cut mt-0.5' });
      const errorLine = h('div', { class: 'err' });
      const actions = h('div', { class: 'flex flex-wrap gap-2' });
      const box = (label, value) => h('div', { class: 'min-w-0 rounded-ctl bg-inset px-2.5 py-2' }, h('div', { class: 'lbl' }, label), value);
      const term = R.term('Logs · ao vivo', h('button', { class: 'chip', onclick: () => term.set([]) }, 'limpar'));
      const side = h('aside', { class: 'card flush md-side' },
        h('div', { class: 'flex flex-col gap-2.5 px-4 py-3.5' },
          h('div', { class: 'flex items-center justify-between' }, h('span', { class: 'lbl' }, 'Selecionado'), stateChip),
          name, desc,
          h('div', { class: 'grid grid-cols-2 gap-2' }, box('Endereço', url), box('Grupo · modo', place)),
          errorLine, actions),
        h('div', { class: 'col fill !gap-0' }, R.fold(term.el, 'systems.logs')));
      const el = h('div', { class: 'screen fit' }, head.el, h('div', { class: 'md' }, main, R.sideHandle(side, 'systems.lado', 'selecionado', false, 'sistemas'), side));

      const cur = () => list.find((s) => keyOf(s) === selected);

      async function act(s, what, ok) {
        if (s.read_only) return R.toast(`${s.name} é só observação`, 'err');
        if (!ok && confirms[s.group] && !confirm(`${VERB[what]} ${s.name} (${groups[s.group]})?`)) return;
        const key = keyOf(s);
        busy.add(key);
        draw();
        try {
          await R.rpc('system_' + what, { project: s.project, id: s.id });
          R.toast(`${s.name}: ${{ start: 'iniciando…', stop: 'parando…', restart: 'reiniciando…' }[what]}`);
        } catch (e) {
          R.toast(e.message, 'err');
        }
        setTimeout(() => {
          busy.delete(key);
          if (alive) draw();
        }, 1500);
      }
      const toggle = (s) => act(s, isUp(s) ? 'stop' : 'start');
      function startGroup(items) {
        const down = items.filter((s) => !s.read_only && !isUp(s));
        // um ok só para o grupo inteiro
        if (down.length && confirms[down[0].group] && !confirm(`Iniciar ${down.length} sistema(s) de ${down[0].grupo} (${groups[down[0].group]})?`)) return;
        down.forEach((s) => act(s, 'start', true));
      }

      async function pullLog() {
        clearTimeout(logTimer);
        const run = ++logRun;
        const s = cur();
        if (s && !R.paused()) {
          const key = selected;
          try {
            const text = await R.rpc('system_log', { project: s.project, id: s.id });
            if (alive && key === selected) term.set(text ? text.split('\n') : []);
          } catch (e) {}
        }
        if (alive && run === logRun) logTimer = setTimeout(pullLog, 1500);
      }

      function select(key, scroll) {
        if (selected !== key) {
          selected = key;
          term.set([], 'lendo…');
          pullLog();
        }
        draw();
        if (scroll) listEl.querySelector('.lr.sel')?.scrollIntoView({ block: 'nearest' });
      }

      function row(s) {
        const key = keyOf(s);
        const working = busy.has(key) || s.activity;
        const up = isUp(s);
        const buttons = h('div', { class: 'flex justify-end gap-1.5' },
          !s.read_only && R.iconBtn(up ? 'stop' : 'play', up ? 'Parar' : 'Iniciar', (e) => { e.stopPropagation(); toggle(s); }, { tone: up ? 'danger' : 'ok', disabled: !!working }),
          R.iconBtn('external', 'Abrir', (e) => { e.stopPropagation(); R.open(s.url); }, { disabled: !s.url }),
          R.iconBtn('logs', 'Logs', (e) => { e.stopPropagation(); select(key); term.body.focus(); }));
        return h('div', {
          class: 'lr tall click !grid grid-cols-[10px_minmax(0,1.6fr)_minmax(0,1fr)_84px_104px] !gap-3' + (key === selected ? ' sel' : ''),
          role: 'listitem', tabindex: '0', 'aria-current': key === selected ? 'true' : null, onclick: () => select(key),
        },
          h('i', { class: 'dot ' + s.state, 'aria-hidden': 'true' }),
          h('div', { class: 'main' }, h('b', {}, s.name), h('div', { class: 'sub', title: s.error || s.description }, s.error ? h('span', { class: 't-bad' }, 'erro: ' + s.error) : s.description)),
          h('span', { class: 'cut mono text-[11.5px] text-subtle', title: s.url }, s.url || ''),
          R.chip(working && !s.activity ? '…' : s.activity || LABEL[s.state] || s.state, TONE[s.state]),
          buttons);
      }

      function drawSide() {
        const s = cur();
        side.style.visibility = s ? '' : 'hidden';
        if (!s) return;
        const up = isUp(s);
        const working = busy.has(keyOf(s)) || !!s.activity;
        stateChip.replaceChildren(h('span', { class: 'chip ' + TONE[s.state] }, h('i', { class: 'dot !size-1.5 ' + s.state }), s.activity || LABEL[s.state] || s.state));
        name.textContent = s.name;
        desc.textContent = s.description || '';
        url.textContent = s.url ? s.url.replace(/^https?:\/\//, '') : '—';
        url.title = s.url || '';
        place.textContent = `${s.grupo} · ${groups[s.group] || '—'}`;
        errorLine.textContent = s.error || '';
        errorLine.style.display = s.error ? '' : 'none';
        const sig = [selected, up, working, s.read_only, !!s.url].join();
        if (actions._sig === sig) return;
        actions._sig = sig;
        actions.replaceChildren(...[
          s.read_only ? R.chip('só observação') : up
            ? R.btn('Parar', () => act(cur(), 'stop'), { icon: 'stop', tone: 'danger', disabled: working })
            : R.btn('Iniciar', () => act(cur(), 'start'), { icon: 'play', tone: 'primary', disabled: working }),
          !s.read_only && R.btn('Reiniciar', () => act(cur(), 'restart'), { icon: 'refresh', disabled: working || !up }),
          R.btn('Abrir', () => R.open(cur().url), { icon: 'external', disabled: !s.url }),
          h('div', { class: 'grow' }),
          R.btn('Editar', () => edit(selected)),
        ].filter(Boolean));
      }

      function draw() {
        const run = list.filter((s) => s.state === 'running').length;
        head.sub.replaceChildren(h('span', { class: 't-ok' }, `${run} no ar`), ` · ${list.length} cadastrados`);
        groups.forEach((n, i) => seg && seg.label(String(i), `${n} · ${list.filter((s) => s.group === i).length}`));
        const mine = list.filter((s) => s.group === tab && (!query || `${s.name} ${s.description} ${s.url} ${s.grupo}`.toLowerCase().includes(query)));
        rows = [];
        const nodes = [];
        for (const grupo of [...new Set(mine.map((s) => s.grupo))]) {
          const items = mine.filter((s) => s.grupo === grupo);
          const up = items.filter((s) => s.state === 'running').length;
          const key = tab + '/' + grupo;
          const open = !folded.has(key) || !!query;
          nodes.push(h('div', { class: 'group-head' },
            h('button', { class: 'flex items-center gap-2', 'aria-expanded': open ? 'true' : 'false', onclick: () => { open ? folded.add(key) : folded.delete(key); draw(); } },
              h('span', { class: 'text-dim', 'aria-hidden': 'true' }, open ? '▾' : '▸'), h('b', { class: 'capitalize' }, grupo)),
            R.chip(`${items.length} ${items.length === 1 ? 'sistema' : 'sistemas'}`),
            h('span', { class: 'text-[11.5px] ' + (up ? 't-ok' : 't-dim') }, `${up} de ${items.length} no ar`),
            h('div', { class: 'grow' }),
            R.btn('Iniciar grupo', () => startGroup(items), { icon: 'play', small: true, disabled: !items.some((s) => !s.read_only && !isUp(s)) })));
          if (open) items.forEach((s) => { rows.push(s); nodes.push(row(s)); });
        }
        if (!mine.length) nodes.push(R.empty('server', 'Nada por aqui', query ? 'Nenhum sistema com esse filtro.' : 'Nenhum sistema neste grupo. Ajuste em Criar › Grupos.'));
        if (rows.length && !rows.some((s) => keyOf(s) === selected)) {
          selected = keyOf(rows.find((s) => s.state === 'running') || rows[0]);
          term.set([], 'lendo…');
          pullLog();
        }
        // só troca o que mudou, para não perder o foco a cada atualização
        const sig = JSON.stringify([nodes.map((n) => n.outerHTML)]);
        if (listEl._sig !== sig) {
          listEl._sig = sig;
          const keep = listEl.scrollTop;
          listEl.replaceChildren(...nodes);
          listEl.scrollTop = keep;
        }
        drawSide();
      }

      let off = () => {};
      R.rpc('groups').then((g) => {
        groups = g.list;
        confirms = g.confirm || confirms;
        if (tab == null || tab >= groups.length) tab = g.rest;
      }).catch(() => { if (tab == null) tab = 1; }).finally(() => {
        if (!alive) return;
        buildSeg();
        listEl.replaceChildren(h('div', { class: 'px-4 py-3' }, R.skeleton()));
        off = R.feed('systems', (l) => { list = l; draw(); });
        pullLog();
      });

      function move(delta) {
        if (!rows.length) return;
        const i = rows.findIndex((s) => keyOf(s) === selected);
        select(keyOf(rows[Math.max(0, Math.min(rows.length - 1, i + delta))]), true);
      }

      return {
        el,
        keys: [['↑↓', 'navegar'], ['Enter', 'iniciar/parar'], ['o', 'abrir'], ['l', 'logs'], ['p', 'painel']],
        onKey: (e) => {
          if (e.ctrlKey) return false;
          const s = cur();
          if (e.key === 'ArrowDown' || e.key === 'j') move(1);
          else if (e.key === 'ArrowUp' || e.key === 'k') move(-1);
          else if (e.key === 'Enter' && s) toggle(s);
          else if (e.key === 's' && s && !isUp(s)) act(s, 'start');
          else if (e.key === 'x' && s && isUp(s)) act(s, 'stop');
          else if (e.key === 'o' && s && s.url) R.open(s.url);
          else if (e.key === 'l') term.body.focus();
          else return false;
          return true;
        },
        destroy: () => {
          alive = false;
          off();
          clearTimeout(logTimer);
        },
      };
    },
  };
})();
