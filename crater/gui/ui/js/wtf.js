// HOJE: o painel do dia (antigas Início + WTF). Os dados são os painéis do `wtf.toml`; cada tipo tem seu lugar fixo na
// tela e o regolith-api faz a busca. Tipos sem lugar próprio viram um cartão comum.
(() => {
  const { h } = R;
  const MONTHS = ['janeiro', 'fevereiro', 'março', 'abril', 'maio', 'junho', 'julho', 'agosto', 'setembro', 'outubro', 'novembro', 'dezembro'];
  const AZ_TYPE = { Bug: 'bad', PBI: 'info', Task: 'ok', Feature: 'acc' };
  const AZ_TONE = { red: 'bad', yellow: 'warn', green: 'ok', cyan: 'info', blue: 'info', magenta: 'acc' };
  // sem `title` no wtf.toml o painel chega com o nome do tipo: usa o rótulo da tela
  const named = (p, fallback) => (p.title && p.title.toLowerCase() !== p.kind ? p.title : fallback);
  const clock = () => new Date().toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' });
  const section = (title, ...right) => h('div', { class: 'flex items-center gap-2' }, h('span', { class: 'lbl grow' }, title), right);
  const error = (msg) => h('div', { class: 'err mt-2' }, msg);

  // painéis genéricos (sem lugar fixo na tela)
  const generic = {
    resources: (d) => h('div', { class: 'kv' },
      h('span', {}, 'CPU'), h('span', { class: 'mono' }, d.cpu == null ? '–' : Math.round(d.cpu) + '%'),
      d.mem && [h('span', {}, 'RAM'), h('span', { class: 'mono' }, `${(d.mem.used_kb / 1048576).toFixed(1)} / ${(d.mem.total_kb / 1048576).toFixed(1)} GB`), h('span', {}, 'swap'), h('span', { class: 'mono' }, Math.round(d.mem.swap_percent) + '%')]),
    notes: (d) => h('div', { class: 'select-text whitespace-pre-wrap' }, d.text || '(vazio)'),
    hackernews: (d) => h('div', {}, d.slice(0, 8).map((s) => h('button', { class: 'item', onclick: () => R.open(s.url || `https://news.ycombinator.com/item?id=${s.id}`) },
      h('span', { class: 'pts' }, s.score), h('span', { class: 'tt cut' }, s.title)))),
    urlcheck: (d) => h('div', {}, d.map((u) => h('button', { class: 'item', onclick: () => R.open(u.url) },
      h('i', { class: 'dot ' + (u.state.up ? 'ok' : 'bad') }), h('span', { class: 'tt cut' }, u.url), h('span', { class: 'meta' }, u.state.up ? `no ar · ${u.state.ms} ms` : u.state.error)))),
    claude: (d) => R.smithMini(d),
  };

  function azdoView(card, state) {
    return (d, p) => {
      const items = [];
      const other = [];
      for (const r of d.rows) {
        if (r.parts.length < 4) { other.push(r); continue; }
        const [id, type, st, title] = r.parts.map((x) => x.text.trim());
        const tags = (title.match(/^(\s*\[[^\]]*\])+/) || [''])[0];
        items.push({ url: r.url, id, type, st, tone: AZ_TONE[r.parts[2].color] || '', tags, title: title.slice(tags.length) });
      }
      const filtered = items.filter((x) => state.filter === 'all' || x.type === state.filter);
      // sem rolagem dentro do cartão: mostra o que cabe e o rodapé abre o resto
      const fit = Math.max(6, Math.floor((innerHeight - 590) / 36));
      const rows = state.all ? filtered : filtered.slice(0, fit);
      const tab = (k, t) => h('button', { class: 'chip' + (state.filter === k ? ' acc' : ''), 'aria-pressed': state.filter === k ? 'true' : 'false', onclick: () => { state.filter = k; card.redraw(); } }, t);
      const line = (x) => h('button', { class: 'lr !grid grid-cols-[60px_44px_118px_minmax(0,1fr)]', title: x.tags + x.title, onclick: () => R.open(x.url) },
        h('span', { class: 'mono text-[11.5px] text-dim' }, x.id),
        R.chip(x.type, AZ_TYPE[x.type] || '', { style: { padding: '0 4px' } }),
        h('span', {}, R.chip(x.st, x.tone)),
        h('span', { class: 'cut' }, h('span', { class: 'text-dim' }, x.tags + ' '), x.title));
      card.el.className = 'card flush';
      card.el.replaceChildren(
        h('div', { class: 'card-head' },
          h('div', { class: 'grow' }, h('div', { class: 'lbl' }, named(p, 'Azure DevOps')), h('div', { class: 'sub' }, d.header)),
          tab('all', `Todos ${items.length}`), tab('Bug', 'Bugs'), tab('PBI', 'PBIs')),
        ...rows.map(line),
        ...(!rows.length ? [h('div', { class: 'lr text-dim' }, 'nenhum item')] : []),
        ...other.slice(0, 3).map((r) => h('button', { class: 'lr text-[11.5px]', onclick: () => R.open(r.url) }, h('span', { class: 'cut mono' }, r.parts.map((x) => x.text).join(' ')))),
        ...(filtered.length > fit ? [h('button', { class: 'lr justify-between font-medium text-[var(--x-accent2)]', onclick: () => { state.all = !state.all; card.redraw(); } }, h('span', {}, state.all ? 'Mostrar menos' : `Ver os ${filtered.length} itens`), h('span', {}, state.all ? '↑' : '→'))] : []));
    };
  }

  function githubView(card, state) {
    return (d, p) => {
      const cur = Math.min(state.repo || 0, d.length - 1);
      const r = d[cur];
      const prs = (title, list) => list.length > 0 && h('div', { class: 'mt-2' }, h('div', { class: 'lbl' }, title),
        list.slice(0, 4).map((x) => h('button', { class: 'item', title: `${x.title} · ${x.author}`, onclick: () => R.open(x.url) }, h('span', { class: 'pts' }, '#' + x.number), h('span', { class: 'tt cut' }, x.title))));
      card.el.replaceChildren(
        h('div', { class: 'lbl' }, named(p, 'GitHub')),
        h('div', { class: 'mt-2 flex flex-wrap gap-1.5' }, d.map((repo, i) => h('button', { class: 'chip' + (i === cur ? ' acc' : ''), 'aria-pressed': i === cur ? 'true' : 'false', onclick: () => { state.repo = i; card.redraw(); } }, repo.name.split('/').pop()))),
        !r ? error('sem repositórios') : r.error ? error(r.error) : h('div', {},
          h('div', { class: 'mt-2 flex flex-wrap items-center gap-2' },
            R.chip(`${r.body.open_prs}${r.body.prs_capped ? '+' : ''} PRs`, r.body.open_prs ? 'info' : ''),
            R.chip(`${r.body.open_issues} issues`), R.chip(`★ ${r.body.stars}`),
            R.btn('abrir ↗', () => R.open(r.url), { small: true })),
          prs('esperando meu review', r.body.review_requests), prs('meus PRs', r.body.my_prs)));
    };
  }

  function todoistView(card, ctx) {
    const input = h('input', { class: 'input sm mt-2', placeholder: 'nova tarefa para hoje…', 'aria-label': 'Nova tarefa', onkeydown: async (e) => {
      if (e.key !== 'Enter' || !input.value.trim()) return;
      try { await R.rpc('todoist_add', { ...ctx.at, text: input.value }); input.value = ''; R.toast('Tarefa criada', 'ok'); card.load(); } catch (er) { R.toast(er.message, 'err'); }
    } });
    const list = h('div', { class: 'mt-1' });
    const count = h('span', { class: 'sub' });
    const head = section('Todoist', count);
    return (d) => {
      count.textContent = `${d.length} ${d.length === 1 ? 'tarefa' : 'tarefas'}`;
      list.replaceChildren(...d.map((t) => {
        const box = h('input', { type: 'checkbox', class: 'mt-0.5', onchange: async () => {
          row.classList.add('opacity-40', 'line-through');
          try { await R.rpc('todoist_close', { ...ctx.at, task: t.id }); } catch (er) { row.classList.remove('opacity-40', 'line-through'); box.checked = false; R.toast(er.message, 'err'); }
        } });
        const row = h('label', { class: 'flex items-start gap-2.5 border-t border-line py-2' }, box,
          h('span', { class: 'min-w-0' }, h('span', { class: 'block' }, t.content), t.due_string && h('span', { class: 'block text-[11px] text-dim' }, t.due_string)));
        return row;
      }), ...(!d.length ? [h('div', { class: 'py-2 text-dim' }, 'nada para hoje')] : []));
      // o campo fica no lugar entre atualizações: não perde o foco nem o texto
      if (!card.el.contains(input)) card.el.replaceChildren(head, list, input);
    };
  }

  function feedView(card, state) {
    return (d, p) => {
      const cur = Math.min(state.repo || 0, d.length - 1);
      const src = d[cur];
      const items = (src && src.items) || [];
      card.el.replaceChildren(
        section(named(p, 'Notícias')),
        h('div', { class: 'mt-2 flex flex-wrap gap-1.5' }, d.map((x, i) => h('button', { class: 'chip' + (i === cur ? ' acc' : ''), onclick: () => { state.repo = i; card.redraw(); } }, x.source))),
        !src ? error('sem feeds') : src.error ? error(src.error) : h('div', { class: 'mt-1' },
          items.slice(0, state.all ? 30 : 3).map((i) => h('button', { class: 'item', title: i.title, onclick: () => R.open(i.link) }, h('span', { class: 'tt cut' }, i.title))),
          items.length > 3 && h('button', { class: 'item text-[var(--x-accent2)]', onclick: () => { state.all = !state.all; card.redraw(); } }, state.all ? 'mostrar menos' : `ver mais ${Math.min(30, items.length) - 3}`)));
    };
  }

  function calendarCard() {
    const now = new Date();
    const first = new Date(now.getFullYear(), now.getMonth(), 1).getDay();
    const days = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
    const cells = ['D', 'S', 'T', 'Q', 'Q', 'S', 'S'].map((d) => h('span', { class: 'text-[10.5px] text-dim' }, d));
    for (let i = 0; i < first; i++) cells.push(h('span'));
    for (let d = 1; d <= days; d++) {
      const today = d === now.getDate();
      cells.push(h('span', { class: 'flex h-6 items-center justify-center rounded-[7px] text-xs ' + (today ? 'bg-accent font-bold text-accent-fg' : 'text-subtle'), 'aria-current': today ? 'date' : null }, d));
    }
    return h('div', { class: 'card' }, section('Calendário', h('b', {}, `${MONTHS[now.getMonth()]} ${now.getFullYear()}`)), h('div', { class: 'mt-2.5 grid grid-cols-7 gap-0.5 text-center' }, cells));
  }

  R.views.wtf = {
    label: 'Hoje',
    icon: 'bolt',
    render() {
      const offs = [];
      let panelsOff = [];
      let loaders = [];
      let weather = '';
      const day = () => new Date().toLocaleDateString('pt-BR', { weekday: 'long', day: 'numeric', month: 'long' }).replace('-feira', '');
      const updated = h('span', { class: 'sub' });
      const pagesHost = h('div');
      const refresh = () => loaders.forEach((f) => f());
      const head = R.head('Hoje', day(), updated, pagesHost, R.btn('Atualizar', refresh, { icon: 'refresh', kbd: 'r' }));
      const subtitle = () => (head.sub.textContent = day() + (weather ? ' · ' + weather : ''));

      const kpiHost = h('div', { class: 'tiles' });
      const left = h('div', { class: 'col flex-[1.9]' });
      const right = h('div', { class: 'col !gap-2.5 min-w-[320px] max-w-[420px] flex-1' });
      const el = h('div', { class: 'screen' }, head.el, kpiHost, h('div', { class: 'md items-start' }, left, R.sideHandle(right, 'wtf.lado', 'agenda e feed', false, 'painéis'), right));

      // indicadores que não dependem do wtf.toml
      const kSys = R.stat({ label: 'Sistemas no ar', onclick: () => R.go('systems') });
      const kGpu = R.stat({ label: 'GPU', onclick: () => R.go('gpu') });
      let groupNames = ['Produção', 'Local'];
      R.rpc('groups').then((g) => (groupNames = g.list)).catch(() => {});
      offs.push(R.feed('systems', (list) => {
        const up = list.filter((s) => s.state === 'running').length;
        const per = groupNames.map((n, i) => `${n.toLowerCase()} ${list.filter((s) => s.group === i).length}`).join(' · ');
        kSys.set(up, `de ${list.length} · ${per}`, up ? 't-ok' : 't-dim');
      }));
      offs.push(R.poll(async () => {
        const g = await R.rpc('gpu');
        const s = g.sample;
        if (!s) return kGpu.set('–', g.wsl ? 'sem leitura' : 'fora do WSL', 't-dim');
        const mode = g.daemon ? (g.daemon.mem_target < 5000 ? 'Economia' : 'Desempenho') : 'daemon offline';
        kGpu.set(s.util + '%', `${s.temp}° · ${Math.round(s.watts)} W · ${mode}`, 't-hot');
      }, 5));

      function show(page) {
        panelsOff.splice(0).forEach((f) => f());
        loaders = [];
        weather = '';
        subtitle();
        const kinds = page.panels.map((p) => p.kind);
        const kPr = kinds.includes('github') && R.stat({ label: 'Pull requests' });
        const kAz = kinds.includes('azdo') && R.stat({ label: 'Azure DevOps' });
        const kSite = kinds.includes('system') && R.stat({ label: 'Site' });
        kpiHost.replaceChildren(...[kSys, kPr, kAz, kGpu, kSite].filter(Boolean).map((k) => k.el));
        const gitCard = h('div', { class: 'card flush' });
        const gitRow = h('div', { class: 'grid grid-cols-2 gap-px bg-[var(--border)]' });
        gitCard.append(h('div', { class: 'card-head !py-2' }, h('span', { class: 'lbl' }, 'Git')), gitRow);
        R.fold(gitCard, 'today.git');
        const repos = new Map(); // painel -> repositórios lidos
        const prTotals = () => {
          const all = [...repos.values()].flat().filter((r) => r.body);
          const prs = all.reduce((a, r) => a + r.body.open_prs, 0);
          const issues = all.reduce((a, r) => a + r.body.open_issues, 0);
          const top = all.filter((r) => r.body.open_prs).sort((a, b) => b.body.open_prs - a.body.open_prs)[0];
          kPr.set(prs, `${top ? top.name.split('/').pop() + ' · ' : ''}${issues} issues`, 't-info');
          kPr.el.onclick = top ? () => R.open(top.url) : null;
        };

        const columns = { azdo: [], github: [], other: [], calendar: [], todoist: [], feed: [] };
        for (const p of page.panels) {
          const ctx = { at: { page: page.index, index: p.index } };
          const state = { filter: 'all', all: false, repo: 0 };
          if (p.kind === 'calendar') { columns.calendar.push(R.fold(calendarCard(), 'today.calendar')); continue; }
          if (p.kind === 'ipinfo') continue; // barra de status
          const card = { el: h('div', { class: 'card' }, section(p.title || p.kind), R.skeleton()) };
          let view = null;
          let last = null;
          card.redraw = () => last != null && view(last, p);
          // os do GitHub recolhem juntos, no cartão Git
          if (!['github', 'weather', 'system'].includes(p.kind)) R.fold(card.el, `today.${p.kind}.${p.index}`);
          let fail = (msg) => card.el.replaceChildren(section(p.title || p.kind), error(msg));
          if (p.kind === 'azdo') {
            const draw = azdoView(card, state);
            view = (d) => {
              draw(d, p);
              const n = d.rows.filter((r) => r.parts.length >= 4).length;
              kAz.set(n, `itens abertos · ${d.header.split('·')[0].split('/').pop().trim()}`, 't-warn');
              const first = d.rows[0];
              kAz.el.onclick = first ? () => R.open(first.url.replace(/\/_workitems\/.*$/, '/_workitems')) : null;
            };
            columns.azdo.push(card.el);
          } else if (p.kind === 'github') {
            card.el.className = 'card !rounded-none !border-0';
            const draw = githubView(card, state);
            view = (d) => { draw(d, p); repos.set(p.index, d); prTotals(); };
            columns.github.push(card.el);
          } else if (p.kind === 'todoist') {
            const draw = todoistView(card, ctx);
            view = (d) => draw(d);
            columns.todoist.push(card.el);
          } else if (p.kind === 'feed') {
            view = feedView(card, state);
            columns.feed.push(card.el);
          } else if (p.kind === 'weather') {
            view = (d) => { weather = d.summary ? `${p.city || ''}, ${d.summary}` : ''; subtitle(); };
            fail = () => {};
          } else if (p.kind === 'system') {
            view = (d) => {
              const c = d.check;
              kSite.el.classList.toggle('bad', !c.up);
              kSite.el.title = d.url;
              kSite.el.onclick = () => R.open(d.url);
              c.up ? kSite.set('no ar', `${c.ms} ms · ${d.url.replace(/^https?:\/\//, '')}`, 't-ok') : kSite.set(c.error, `falhou ${clock()} · ${d.url.replace(/^https?:\/\//, '')}`, 't-bad');
            };
            fail = (msg) => { kSite.el.classList.add('bad'); kSite.set('erro', msg, 't-bad'); };
          } else {
            const fn = generic[p.kind];
            view = (d) => card.el.replaceChildren(section(p.title || p.kind), h('div', { class: 'mt-2' }, fn ? fn(d) : h('pre', { class: 'mono-pre' }, JSON.stringify(d, null, 1))));
            columns.other.push(card.el);
          }
          card.load = async () => {
            try {
              const r = await R.rpc('home_panel', { page: page.index, index: p.index }, 60000);
              if (r.error) return fail(r.error);
              last = r.data;
              view(last, p);
              updated.textContent = 'atualizado ' + clock();
            } catch (e) {
              fail(e.message);
            }
          };
          loaders.push(card.load);
          panelsOff.push(R.poll(card.load, Math.max(p.refresh || 60, 10)));
        }
        gitRow.append(...columns.github);
        // número ímpar de painéis do GitHub: o último ocupa a linha toda
        if (columns.github.length % 2) columns.github[columns.github.length - 1].classList.add('col-span-2');
        left.replaceChildren(...columns.azdo, ...(columns.github.length ? [gitCard] : []), ...columns.other);
        right.replaceChildren(...columns.calendar, ...columns.todoist, ...columns.feed);
        right.style.display = right.childElementCount ? '' : 'none';
        left.style.display = left.childElementCount ? '' : 'none';
      }

      R.rpc('home_layout').then((layout) => {
        if (layout.error) R.toast('wtf.toml: ' + layout.error, 'err');
        if (layout.pages.length > 1) {
          pagesHost.replaceChildren(R.seg(layout.pages.map((p) => [String(p.index), p.name]), '0', (k) => show(layout.pages[+k])).el);
        }
        show(layout.pages[0]);
      }).catch((e) => R.toast(e.message, 'err'));

      return {
        el,
        keys: [['r', 'atualizar']],
        onKey: (e) => {
          if (e.key !== 'r' || e.ctrlKey) return false;
          refresh();
          return true;
        },
        destroy: () => [...offs, ...panelsOff].forEach((f) => f()),
      };
    },
  };
})();
