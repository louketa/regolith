// Prospecção em três passos: buscar, escolher, enviar. Dados e ações vêm do regolith-api (`prospect`, `prospect_do`).
(() => {
  const { h } = R;
  const WHO = {
    bairro: ['Clientes perto de mim', 'comércios da sua vizinhança'],
    brasil: ['Clientes no Brasil', 'pequenos negócios de uma cidade'],
    servicos: ['Serviços PJ / freela', 'agências e empresas de tecnologia'],
  };
  const RAMO = { todos: 'Todos', alimentacao: 'Alimentação', beleza: 'Beleza', pet: 'Pet', saude: 'Saúde', lojas: 'Lojas' };
  // aba -> status que ela mostra; o texto do vazio diz o que fazer
  const TABS = [
    ['revisar', 'Para revisar', ['novo'], 'Nada para revisar. Faça uma busca acima.'],
    ['fila', 'Prontos para enviar', ['aprovado', 'falhou'], 'Ninguém aprovado ainda. Aprove em "Para revisar".'],
    ['enviados', 'Enviados', ['aberto'], 'Nenhuma conversa aberta ainda.'],
    ['recusados', 'Descartados', ['recusado'], 'Nada descartado.'],
  ];
  const ui = { mode: 'bairro', tab: 'revisar', ramo: 'todos', estado: '', estadoNome: '', cidade: null, states: [], cities: [], channel: 'whatsapp', interval: 3, list: '', marked: new Set(), open: new Set() };

  R.views.prospect = {
    label: 'Prospecção',
    icon: 'users',
    render() {
      let data = null;
      let seen = '';
      const search = h('div', { class: 'card pr-step' });
      const queues = h('div', { class: 'pr-queues' });
      const tabs = h('div', { class: 'pr-tabs' });
      const actions = h('div', { class: 'pr-actions' });
      const list = h('div', { class: 'pr-list' });
      const last = h('span', { class: 'pr-last mono' }, 'parado');
      const log = h('div', { class: 'logbox' });

      const button = (label, fn, cls = '') => h('button', { class: 'btn ' + cls, onclick: (e) => { e.stopPropagation(); fn(); } }, label);
      const call = async (args) => R.rpc('prospect_do', { args });
      const act = async (args, ok) => {
        try { await call(args); if (ok) R.toast(ok, 'ok'); setTimeout(load, 300); } catch (e) { R.toast(e.message, 'err'); }
      };
      const tab = () => TABS.find((t) => t[0] === ui.tab);
      const leadsOf = (t) => data.leads.filter((l) => l.mode === ui.mode && t[2].includes(l.status));
      const field = (type, value, on, width, placeholder) => h('input', { class: 'pr-input', type, value, min: 1, placeholder, style: { width }, oninput: (e) => on(e.target.value) });
      const redraw = () => { drawSearch(); draw(); };

      // estado e cidade vêm do IBGE; o `prospeccao.toml` só diz o que vem escolhido
      let loading = false;
      async function loadPlaces(uf) {
        if (loading) return;
        loading = true;
        try {
          if (!ui.states.length) ui.states = await R.rpc('states', {}, 15000);
          ui.estado = uf || ui.estado || data.estado || 'SP';
          ui.estadoNome = (ui.states.find((s) => s.uf === ui.estado) || {}).name || '';
          ui.cities = await R.rpc('cities', { uf: ui.estado }, 15000);
          // '' = estado inteiro
          if (ui.cidade === null) ui.cidade = ui.estado === data.estado && ui.cities.includes(data.cidade) ? data.cidade : '';
          loading = false;
          drawSearch();
        } catch (e) {
          loading = false;
          R.toast(e.message, 'err');
        }
      }
      function placeSelects() {
        if (!ui.cities.length) { loadPlaces(); return h('span', { class: 'text-xs text-dim' }, 'carregando estados do IBGE…'); }
        const pick = (value, options, onchange, width) => {
          const s = h('select', { class: 'pr-input', style: { width }, onchange: (e) => onchange(e.target.value) }, options.map(([v, label]) => h('option', { value: v }, label)));
          s.value = value;
          return s;
        };
        return [
          pick(ui.estado, ui.states.map((s) => [s.uf, s.name]), (uf) => { ui.cidade = ''; ui.cities = []; loadPlaces(uf); drawSearch(); }, '190px'),
          pick(ui.cidade || '', [['', 'Estado inteiro'], ...ui.cities.map((c) => [c, c])], (c) => { ui.cidade = c; }, '220px'),
        ];
      }

      function drawSearch() {
        const who = h('div', { class: 'pr-who' }, Object.entries(WHO).map(([k, [title, sub]]) =>
          h('button', { class: ui.mode === k ? 'on' : '', onclick: () => { ui.mode = k; ui.tab = 'revisar'; ui.marked.clear(); redraw(); } }, h('b', {}, title), h('span', {}, sub))));
        const options = h('div', { class: 'pr-row' },
          ui.mode !== 'servicos' && data.ramos.map((r) => h('button', { class: 'pr-pill' + (ui.ramo === r ? ' on' : ''), onclick: () => { ui.ramo = r; drawSearch(); } }, RAMO[r] || r)),
          ui.mode !== 'bairro' && placeSelects(),
          h('div', { style: { flex: 1 } }),
          button('Buscar empresas', () => act(['search', '--mode', ui.mode, '--ramo', ui.ramo, `--cidade=${ui.cidade || ''}`, `--estado=${ui.estadoNome}`, `--uf=${ui.estado}`], 'Busca iniciada, os resultados aparecem em "Para revisar"'), 'primary'));
        search.replaceChildren(h('div', { class: 'eyebrow' }, '1. Quem você procura?'), who, options);
      }

      // envia os marcados: guarda numa lista (grupo) e, se pedido, já começa
      async function send(start) {
        const queued = leadsOf(tab()).map((l) => l.id);
        const marked = queued.filter((id) => ui.marked.has(id));
        const ids = marked.length ? marked : queued;
        const name = ui.list.trim().replace(/^-+/, '') || `${ui.mode}-${ui.channel}`;
        try {
          await call(['group', name, '--channel', ui.channel, '--interval', String(ui.interval), ...ids]);
          if (start) await call(['run', name]);
          ui.marked.clear();
          R.toast(start ? 'Envio iniciado. Confira cada conversa e aperte Enviar.' : `Guardados na lista ${name}`, 'ok');
          setTimeout(load, 300);
        } catch (e) { R.toast(e.message, 'err'); }
      }

      function setStatus(ids, status, ok) {
        ids.forEach((id) => ui.marked.delete(id));
        act(['status', status, ...ids], ok);
      }

      function drawActions() {
        const leads = leadsOf(tab());
        const ids = leads.filter((l) => ui.marked.has(l.id)).map((l) => l.id);
        if (!leads.length) return actions.replaceChildren();
        const all = ids.length === leads.length;
        const head = h('label', { class: 'pr-all' },
          h('input', { type: 'checkbox', checked: all, onclick: () => { leads.forEach((l) => (all ? ui.marked.delete(l.id) : ui.marked.add(l.id))); draw(); } }),
          ids.length ? `${ids.length} selecionado(s)` : 'Selecionar todos');
        const row = h('div', { class: 'pr-row' }, head);
        if (ids.length && ui.tab === 'revisar') row.append(button('Aprovar', () => setStatus(ids, 'aprovado', 'Aprovados'), 'primary'), button('Descartar', () => setStatus(ids, 'recusado'), 'danger'));
        if (ids.length && ui.tab === 'recusados') row.append(button('Recuperar', () => setStatus(ids, 'novo')));
        if (ui.tab === 'fila') {
          row.append(
            R.seg([['whatsapp', 'WhatsApp'], ['email', 'E-mail']], ui.channel, (k) => { ui.channel = k; }).el,
            h('span', {}, 'um a cada'), field('number', ui.interval, (v) => { ui.interval = Math.max(1, +v || 1); }, '64px'), h('span', {}, 'min'),
            field('text', ui.list, (v) => { ui.list = v; }, '170px', 'Nome da lista (opcional)'),
            button('Só guardar', () => send(false)), button(`▶ Começar envio (${ids.length || leads.length})`, () => send(true), 'primary'));
        }
        actions.replaceChildren(row);
      }

      function card(l) {
        const open = ui.open.has(l.id);
        const check = h('input', { type: 'checkbox', checked: ui.marked.has(l.id), onclick: (e) => { e.stopPropagation(); e.target.checked ? ui.marked.add(l.id) : ui.marked.delete(l.id); drawActions(); } });
        const line = (k, v) => v && h('div', {}, h('b', {}, k + ': '), v);
        const quick = ui.tab === 'revisar' ? [button('Aprovar', () => setStatus([l.id], 'aprovado'), 'sm primary'), button('Descartar', () => setStatus([l.id], 'recusado'), 'sm danger')]
          : ui.tab === 'recusados' ? [button('Recuperar', () => setStatus([l.id], 'novo'), 'sm')]
          : ui.tab === 'fila' ? [button('Tirar da fila', () => setStatus([l.id], 'novo'), 'sm')] : [];
        return h('div', { class: 'card hover pr-lead', onclick: () => { open ? ui.open.delete(l.id) : ui.open.add(l.id); draw(); } },
          h('div', { class: 'pr-head' }, check,
            h('div', { class: 'pr-name' }, h('b', {}, l.name), h('span', {}, l.address)),
            l.phone && h('span', { class: 'chip ok' }, l.phone), l.email && h('span', { class: 'chip acc' }, 'e-mail'),
            l.status === 'falhou' && h('span', { class: 'chip bad' }, 'falhou'), quick),
          open && h('div', { class: 'pr-more' }, line('Sobre', l.description), line('Telefone', l.phone), line('E-mail', l.email), line('Site', l.site), line('Mapa', l.map), line('Achado em', l.found), line('Enviado em', l.sent_on)));
      }

      function draw() {
        tabs.replaceChildren(h('div', { class: 'eyebrow' }, '2. Escolha e envie'),
          h('div', { class: 'pr-row' }, TABS.map((t) => h('button', { class: 'pr-pill' + (ui.tab === t[0] ? ' on' : ''), onclick: () => { ui.tab = t[0]; ui.marked.clear(); draw(); } }, `${t[1]} (${leadsOf(t).length})`))));
        queues.replaceChildren(...Object.entries(data.groups).map(([name, g]) => h('div', { class: 'card pr-queue' },
          h('div', { class: 'pr-name' }, h('b', {}, name), h('span', {}, `${g.ids.length} contato(s) · ${g.channel === 'email' ? 'E-mail' : 'WhatsApp'} · um a cada ${g.interval} min`)),
          g.running && h('span', { class: 'chip ok' }, 'enviando'),
          button(g.running ? 'Pausar' : 'Começar', () => act([g.running ? 'stop' : 'run', name]), g.running ? 'sm danger' : 'sm primary'),
          button('Excluir', () => act(['delete', name]), 'sm'))));
        const leads = leadsOf(tab());
        list.replaceChildren(...(leads.length ? leads.map(card) : [h('div', { class: 'empty' }, tab()[3])]));
        drawActions();
      }

      async function load() {
        try {
          const d = await R.rpc('prospect');
          const first = !data;
          const key = JSON.stringify([d.leads, d.groups]);
          data = d;
          if (first) drawSearch();
          // não redesenha enquanto se digita: o campo perderia o foco
          const typing = actions.contains(document.activeElement) && document.activeElement.classList.contains('pr-input');
          if (key !== seen && !typing) { seen = key; draw(); }
          last.textContent = d.log[d.log.length - 1] || 'parado';
          const text = d.log.join('\n');
          if (log.textContent !== text) { log.textContent = text; log.scrollTop = log.scrollHeight; log.style.whiteSpace = 'pre-wrap'; }
        } catch (e) { R.toast(e.message, 'err'); }
      }
      load();
      const timer = setInterval(() => { if (!R.paused()) load(); }, 2000);
      return {
        el: h('div', { class: 'pr' },
          h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Prospecção'), h('p', {}, 'Busque, aprove e envie. Nada sai sem você apertar Enviar.'))),
          search,
          h('details', { class: 'card pr-log' }, h('summary', {}, h('b', {}, 'Bot: '), last), log),
          tabs, queues, actions, list),
        destroy: () => clearInterval(timer),
      };
    },
  };
})();
