// SISTEMAS: projetos do `~/.config/regolith/projects` (mesmo registro do TUI), com iniciar/parar, abrir e logs
(() => {
  const { h, icon } = R;

  const LABEL = { running: 'no ar', starting: 'subindo', partial: 'parcial', stopped: 'parado', unreachable: 'inalcançável' };
  const CHIP = { running: 'ok', starting: 'warn', partial: 'warn', stopped: '', unreachable: 'bad' };
  R.views.systems = {
    label: 'Sistemas',
    icon: 'server',
    render() {
      // sub-abas = grupos do `grupos.toml` (os mesmos do TUI); cada sistema chega com o índice do seu
      let groups = ['Produção', 'Local'];
      let tab = 1;
      let mode = R.mode.get();
      let list = [];
      let logKey = null;
      let logTimer = 0;
      const busy = new Set();

      const body = h('div');
      const segHost = h('div');
      let segGroup = null;
      function buildSeg() {
        segGroup = R.seg(groups.map((name, i) => [String(i), name]), String(tab), (k) => { tab = +k; draw(true); });
        segHost.replaceChildren(segGroup.el);
      }
      buildSeg();
      R.rpc('groups').then((g) => { groups = g.list; tab = g.rest; buildSeg(); draw(true); }).catch(() => {});
      const segMode = R.mode.seg((k) => { mode = k; draw(true); });
      const total = h('p', {}, ' ');

      const head = h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Sistemas'), total), h('div', { class: 'grow' }), segMode.el, segHost);

      // gaveta de logs
      const logPre = h('pre', {}, '');
      const logTitle = h('h2', { style: { fontSize: '18px' } }, '');
      const back = h('div', { class: 'drawer-back', onclick: closeLog });
      const drawer = h('div', { class: 'drawer' },
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '12px' } }, h('div', { style: { flex: 1 } }, h('div', { class: 'eyebrow' }, 'logs'), logTitle), h('button', { class: 'btn sm', onclick: closeLog }, icon('close', 16), 'Fechar')),
        logPre);
      document.body.append(back, drawer);

      async function act(s, what) {
        const key = s.project + '/' + s.id;
        busy.add(key);
        draw();
        try {
          await R.rpc(what === 'start' ? 'system_start' : 'system_stop', { project: s.project, id: s.id });
          R.toast(`${s.name}: ${what === 'start' ? 'iniciando…' : 'parando…'}`);
        } catch (e) {
          R.toast(e.message, 'err');
        }
        setTimeout(() => {
          busy.delete(key);
          draw();
        }, 1500);
      }

      async function openLog(s) {
        logKey = { project: s.project, id: s.id };
        logTitle.textContent = s.name;
        back.classList.add('on');
        drawer.classList.add('on');
        const pull = async () => {
          if (!logKey) return;
          try {
            const lines = await R.rpc('system_log', logKey);
            const stick = logPre.scrollTop + logPre.clientHeight >= logPre.scrollHeight - 30;
            logPre.textContent = lines.join('\n') || '(sem saída ainda)';
            if (stick) logPre.scrollTop = logPre.scrollHeight;
          } catch (e) {}
          logTimer = setTimeout(pull, 1500);
        };
        pull();
      }
      function closeLog() {
        logKey = null;
        clearTimeout(logTimer);
        back.classList.remove('on');
        drawer.classList.remove('on');
      }

      function card(s) {
        const key = s.project + '/' + s.id;
        const up = s.state === 'running' || s.state === 'starting' || s.state === 'partial';
        const working = busy.has(key) || s.activity;
        const el = h('div', { class: `card hover sys ${s.state} ${busy.has(key) ? 'busy' : ''}` },
          h('div', { class: 'sys-top' },
            h('i', { class: 'dot ' + s.state }),
            h('div', { style: { flex: 1, minWidth: 0 } }, h('h4', {}, s.name), s.description && h('div', { class: 'desc' }, s.description)),
            h('span', { class: 'chip ' + (CHIP[s.state] || '') }, s.activity || LABEL[s.state] || s.state)),
          s.url && h('div', { class: 'url' }, s.url),
          s.error && h('div', { class: 'err' }, s.error),
          h('div', { class: 'sys-actions' },
            !s.read_only && (up
              ? h('button', { class: 'btn sm danger', disabled: working, onclick: () => act(s, 'stop') }, icon('stop', 14), 'Parar')
              : h('button', { class: 'btn sm primary', disabled: working, onclick: () => act(s, 'start') }, icon('play', 14), 'Iniciar')),
            s.url && h('button', { class: 'btn sm', onclick: () => R.open(s.url) }, icon('external', 14), 'Abrir'),
            h('button', { class: 'btn sm', onclick: () => openLog(s) }, icon('logs', 14), 'Logs'),
            s.read_only && h('span', { class: 'chip' }, 'só observação')));
        return el;
      }

      // modo Lista: uma linha por sistema, só o essencial
      function row(s) {
        const key = s.project + '/' + s.id;
        const up = s.state === 'running' || s.state === 'starting' || s.state === 'partial';
        const working = busy.has(key) || s.activity;
        const ib = (ico, title, fn, cls = '') => h('button', { class: 'icon-btn ' + cls, title, onclick: fn }, icon(ico, 16));
        return h('div', { class: `sys-row ${s.state} ${busy.has(key) ? 'busy' : ''}` },
          h('i', { class: 'dot ' + s.state }),
          h('div', { class: 'sr-name' }, s.name, s.error && h('span', { class: 'err', title: s.error }, ' · erro')),
          h('span', { class: 'chip ' + (CHIP[s.state] || '') }, s.activity || LABEL[s.state] || s.state),
          h('div', { class: 'sr-url mono' }, s.url || ''),
          h('div', { class: 'sr-actions' },
            !s.read_only && (up
              ? ib('stop', 'Parar', () => act(s, 'stop'), working ? 'disabled danger' : 'danger')
              : ib('play', 'Iniciar', () => act(s, 'start'), working ? 'disabled ok' : 'ok')),
            s.url && ib('external', 'Abrir', () => R.open(s.url)),
            ib('logs', 'Logs', () => openLog(s))));
      }

      let first = true;
      function draw(animate) {
        const shown = list.filter((s) => s.group === tab);
        const run = list.filter((s) => s.state === 'running').length;
        total.textContent = `${run} no ar · ${list.length} cadastrados`;
        groups.forEach((name, i) => segGroup.label(String(i), `${name} · ${list.filter((s) => s.group === i).length}`));
        const projects = [...new Set(shown.map((s) => s.project))];
        const next = h('div');
        if (!shown.length) {
          next.append(h('div', { class: 'empty' }, icon('server', 44), h('h2', {}, 'Nada por aqui'), h('div', {}, 'Nenhum sistema neste grupo. Ajuste em Criar › Grupos.')));
        }
        for (const p of projects) {
          const mine = shown.filter((s) => s.project === p);
          const grid = mode === 'list' ? h('div', { class: 'sys-list' }, mine.map(row)) : h('div', { class: 'grid g3' }, mine.map(card));
          if (animate || first) R.stagger(grid, 50);
          next.append(h('div', { class: 'proj' }, h('div', { class: 'proj-head' }, h('h2', {}, p), h('span', { class: 'chip' }, shown.filter((s) => s.project === p).length + ' sistemas')), grid));
        }
        // troca sem piscar: só substitui quando algo mudou
        if (animate || first || body.innerHTML !== next.innerHTML) body.replaceChildren(...next.children);
        first = false;
      }

      const off = R.feed('systems', (l) => {
        list = l;
        draw();
      });
      const el = h('div', {}, head, body);
      return {
        el,
        destroy: () => {
          off();
          closeLog();
          back.remove();
          drawer.remove();
        },
      };
    },
  };
})();
