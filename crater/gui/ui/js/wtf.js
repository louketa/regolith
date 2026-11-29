// WTF: o mesmo dashboard do TUI (`~/.config/regolith/wtf.toml`), com cada painel buscando seus dados no regolith-api
(() => {
  const { h, icon, esc } = R;

  const MONTHS = ['janeiro', 'fevereiro', 'março', 'abril', 'maio', 'junho', 'julho', 'agosto', 'setembro', 'outubro', 'novembro', 'dezembro'];
  const AZ = { red: 'var(--x-red)', blue: 'var(--x-blue)', green: 'var(--x-green)', magenta: 'var(--magenta)', gray: 'var(--dim)', cyan: 'var(--cyan)', yellow: 'var(--x-yellow)' };

  function skeleton() {
    return h('div', {}, h('div', { class: 'skeleton', style: { width: '80%' } }), h('div', { class: 'skeleton', style: { width: '60%' } }), h('div', { class: 'skeleton', style: { width: '70%' } }));
  }

  const renderers = {
    calendar() {
      const now = new Date();
      const first = new Date(now.getFullYear(), now.getMonth(), 1).getDay();
      const days = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
      const cells = ['D', 'S', 'T', 'Q', 'Q', 'S', 'S'].map((d) => h('b', {}, d));
      for (let i = 0; i < first; i++) cells.push(h('i'));
      for (let d = 1; d <= days; d++) cells.push(h('i', { class: d === now.getDate() ? 'today' : '' }, d));
      return h('div', {}, h('div', { style: { fontWeight: 650, marginBottom: '8px' } }, `${MONTHS[now.getMonth()]} ${now.getFullYear()}`), h('div', { class: 'cal' }, cells));
    },
    weather: (d) => h('pre', { class: 'mono-pre' }, d.text),
    system(d) {
      const c = d.check;
      return h('div', { class: 'kv' },
        h('span', {}, 'uptime'), h('span', {}, d.uptime || '—'),
        h('span', {}, 'carga'), h('span', { class: 'mono' }, d.load ? d.load.map((x) => x.toFixed(2)).join('  ') : '—'),
        h('span', {}, 'site'), h('span', {}, h('span', { class: 'chip ' + (c.up ? 'ok' : 'bad') }, c.up ? `no ar · ${c.ms} ms` : c.error)));
    },
    hackernews(d) {
      return h('div', {}, d.map((s) => h('div', { class: 'item', onclick: () => R.open(s.url || `https://news.ycombinator.com/item?id=${s.id}`) },
        h('span', { class: 'pts' }, s.score), h('div', { class: 'tt' }, s.title, h('div', { class: 'meta' }, `${s.by} · ${s.comments} comentários`)))));
    },
    resources(d) {
      const ring = (frac, text, label, color) => {
        const r = R.ring({ size: 88, stroke: 8, color, label });
        r.set(frac, text);
        return r.el;
      };
      return h('div', { style: { display: 'flex', gap: '18px', alignItems: 'center', flexWrap: 'wrap' } },
        ring((d.cpu || 0) / 100, d.cpu == null ? '–' : Math.round(d.cpu) + '%', 'cpu', 'var(--yellow)'),
        d.mem && ring(d.mem.percent / 100, Math.round(d.mem.percent) + '%', 'ram', 'var(--accent2)'),
        d.mem && h('div', { class: 'kv' }, h('span', {}, 'RAM'), h('span', { class: 'mono' }, `${(d.mem.used_kb / 1048576).toFixed(1)} / ${(d.mem.total_kb / 1048576).toFixed(1)} GB`), h('span', {}, 'swap'), h('span', { class: 'mono' }, Math.round(d.mem.swap_percent) + '%')));
    },
    notes: (d) => h('div', { class: 'daily-text', style: { fontSize: '13px' } }, d.text || '(vazio)'),
    github(d, ctx) {
      const repo = ctx.state.repo || 0;
      const tabs = h('div', { class: 'tabs' }, d.map((r, i) => h('button', { class: i === repo ? 'on' : '', onclick: () => { ctx.state.repo = i; ctx.redraw(); } }, r.name.split('/').pop())));
      const r = d[repo];
      if (!r) return h('div', {}, 'sem repositórios');
      const prs = (title, list) => list.length ? h('div', {}, h('div', { class: 'eyebrow', style: { margin: '10px 0 4px' } }, title), list.map((p) => h('div', { class: 'item', onclick: () => R.open(p.url) }, h('span', { class: 'pts' }, '#' + p.number), h('div', { class: 'tt' }, p.title, h('div', { class: 'meta' }, p.author))))) : null;
      if (r.error) return h('div', {}, tabs, h('div', { class: 'err' }, r.error));
      const b = r.body;
      return h('div', {}, tabs,
        h('div', { style: { display: 'flex', gap: '8px', flexWrap: 'wrap' } }, h('span', { class: 'chip acc' }, `★ ${b.stars}`), h('span', { class: 'chip' }, `${b.open_prs}${b.prs_capped ? '+' : ''} PRs`), h('span', { class: 'chip' }, `${b.open_issues} issues`), h('button', { class: 'btn sm', onclick: () => R.open(r.url) }, icon('external', 13), 'abrir')),
        prs('esperando meu review', b.review_requests), prs('meus PRs', b.my_prs));
    },
    azdo(d) {
      return h('div', {}, h('div', { class: 'eyebrow', style: { marginBottom: '6px' } }, d.header),
        d.rows.map((r) => h('div', { class: 'item', onclick: () => R.open(r.url) }, h('div', { class: 'tt' }, r.parts.map((p) => h('span', { class: 'az-part' + (p.bold ? ' bold' : ''), style: p.color ? { color: AZ[p.color] } : {} }, p.text + ' '))))));
    },
    feed(d, ctx) {
      const cur = Math.min(ctx.state.repo || 0, d.length - 1);
      const tabs = h('div', { class: 'tabs' }, d.map((p, i) => h('button', { class: i === cur ? 'on' : '', onclick: () => { ctx.state.repo = i; ctx.redraw(); } }, p.source)));
      const p = d[cur];
      if (!p) return h('div', {}, 'sem feeds');
      return h('div', {}, tabs, p.error ? h('div', { class: 'err' }, p.error) : p.items.map((i) => h('div', { class: 'item', onclick: () => R.open(i.link) }, h('div', { class: 'tt' }, i.title))));
    },
    ipinfo(d) {
      if (d.offline) return h('div', { class: 'err' }, 'sem rede');
      const x = d.details || {};
      return h('div', { class: 'kv' }, h('span', {}, 'IP'), h('span', { class: 'mono' }, d.ip), h('span', {}, 'país'), h('span', {}, d.country || '—'), h('span', {}, 'cidade'), h('span', {}, [x.city, x.region].filter(Boolean).join(', ') || '—'), h('span', {}, 'provedor'), h('span', {}, x.org || '—'));
    },
    urlcheck(d) {
      return h('div', {}, d.map((u) => h('div', { class: 'item', onclick: () => R.open(u.url) }, h('i', { class: 'dot ' + (u.state.up ? 'running' : 'unreachable'), style: { marginTop: '5px' } }), h('div', { class: 'tt' }, u.url), h('span', { class: 'meta' }, u.state.up ? `${u.state.ms} ms` : u.state.error))));
    },
    todoist(d, ctx) {
      const input = h('input', { placeholder: 'nova tarefa para hoje…', onkeydown: async (e) => {
        if (e.key !== 'Enter' || !input.value.trim()) return;
        try { await R.rpc('todoist_add', { ...ctx.at, text: input.value }); input.value = ''; R.toast('Tarefa criada', 'ok'); ctx.refresh(); } catch (er) { R.toast(er.message, 'err'); }
      } });
      return h('div', {}, d.map((t) => {
        const row = h('div', { class: 'todo' },
          h('div', { class: 'chk', onclick: async () => { row.classList.add('done'); try { await R.rpc('todoist_close', { ...ctx.at, task: t.id }); } catch (er) { row.classList.remove('done'); R.toast(er.message, 'err'); } } }),
          h('div', {}, t.content, t.due_string && h('div', { class: 'meta', style: { color: 'var(--dim)', fontSize: '11.5px' } }, t.due_string)));
        return row;
      }), h('div', { class: 'add-row' }, input));
    },
    claude(d) {
      return R.smithMini(d);
    },
  };

  function panel(p, page) {
    const state = { repo: 0 };
    const body = h('div', { class: 'body' }, skeleton());
    const upd = h('span', { class: 'upd' });
    const el = h('div', { class: 'card panel', style: { gridRow: `${p.top + 1} / span ${p.height}`, gridColumn: `${p.left + 1} / span ${p.width}` } },
      h('h3', {}, p.title || p.kind, upd), body);
    let last = null;
    const ctx = { state, at: { page, index: p.index }, redraw: () => draw(last), refresh: () => load() };
    function draw(data) {
      last = data;
      const fn = renderers[p.kind];
      try {
        const keep = body.scrollTop;
        body.replaceChildren(fn(data, ctx));
        body.scrollTop = keep;
      } catch (e) {
        body.replaceChildren(h('div', { class: 'err' }, 'erro ao desenhar: ' + e.message));
      }
    }
    async function load() {
      if (p.kind === 'calendar') return draw({});
      try {
        const r = await R.rpc('home_panel', { page, index: p.index }, 60000);
        if (r.error) body.replaceChildren(h('div', { class: 'err' }, r.error));
        else { draw(r.data); upd.textContent = new Date().toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' }); }
      } catch (e) {
        body.replaceChildren(h('div', { class: 'err' }, e.message));
      }
    }
    return { el, start: () => R.poll(load, Math.max(p.refresh || 60, 10)) };
  }

  R.views.wtf = {
    label: 'WTF',
    icon: 'bolt',
    render() {
      const root = h('div');
      const offs = [];
      let pageIdx = 0;
      let layout = null;
      const grid = h('div', { class: 'wtf-grid' });
      const head = h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'WTF'), h('p', {}, 'o painel do dia: git, tarefas, notícias, sistema')), h('div', { class: 'grow' }));
      root.append(head, grid);

      function show(i) {
        pageIdx = i;
        offs.splice(0).forEach((f) => f());
        const pg = layout.pages[i];
        grid.style.gridTemplateColumns = pg.columns.map((c) => (c > 0 ? `${c * 9}px` : 'minmax(0,1fr)')).join(' ');
        grid.style.gridTemplateRows = pg.rows.map((r) => (r > 0 ? `${r * 22}px` : 'minmax(150px, 1fr)')).join(' ');
        // altura da tela: cada painel rola por dentro (a lista do HN tem 100 itens)
        grid.style.height = 'calc(100vh - 210px)';
        grid.style.minHeight = '560px';
        const ps = pg.panels.map((p) => panel(p, i));
        grid.replaceChildren(...ps.map((p) => p.el));
        R.stagger(grid, 40);
        ps.forEach((p) => offs.push(p.start()));
      }

      R.rpc('home_layout').then((l) => {
        layout = l;
        if (l.error) R.toast('wtf.toml: ' + l.error, 'err');
        if (l.pages.length > 1) {
          const seg = R.seg(l.pages.map((p) => [String(p.index), p.name]), '0', (k) => show(+k));
          head.append(seg.el);
        }
        show(0);
      }).catch((e) => R.toast(e.message, 'err'));

      return { el: root, destroy: () => offs.forEach((f) => f()) };
    },
  };
})();
