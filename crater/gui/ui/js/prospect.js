// Prospecção em três painéis: leads à esquerda, o selecionado no meio, campanhas e log do bot à direita.
// Dados e ações vêm do regolith-api (`prospect`, `prospect_do`).
(() => {
  const { h, icon } = R;
  const WHO = {
    bairro: ['Clientes perto de mim', 'comércios da sua vizinhança'],
    brasil: ['Clientes no Brasil', 'pequenos negócios de uma cidade'],
    servicos: ['Serviços PJ / freela', 'agências e empresas de tecnologia'],
  };
  const RAMO = { todos: 'Todos', alimentacao: 'Alimentação', beleza: 'Beleza', pet: 'Pet', saude: 'Saúde', lojas: 'Lojas' };
  // aba -> status que ela mostra; o texto do vazio diz o que fazer
  const TABS = [
    ['revisar', 'Revisar', ['novo'], 'Nada para revisar. Faça uma busca acima.'],
    ['fila', 'Prontos', ['aprovado', 'falhou'], 'Ninguém aprovado ainda. Aprove em "Revisar".'],
    ['enviados', 'Enviados', ['aberto'], 'Nenhuma conversa aberta ainda.'],
    ['recusados', 'Descartados', ['recusado'], 'Nada descartado.'],
  ];
  const ui = { mode: 'bairro', tab: 'revisar', ramo: 'todos', estado: '', estadoNome: '', cidade: null, states: [], cities: [], channel: 'whatsapp', interval: 3, list: '', marked: new Set(), current: null };

  R.views.prospect = {
    label: 'Prospecção',
    icon: 'users',
    render() {
      let data = null;
      let seen = '';
      let alive = true;

      const funnel = h('div', { class: 'flex items-center gap-2' });
      const head = R.head('Prospecção', 'Busque, aprove e envie. Nada sai sem você apertar Enviar.', funnel);
      const search = h('section', { class: 'card flex flex-wrap items-center gap-3 !px-3 !py-2.5' });
      const last = h('span', { class: 'cut mono max-w-[200px] text-[11px] text-dim max-[1600px]:hidden' }, '');

      // ---------- lista ----------
      const tabsHost = h('div', { class: 'flex flex-wrap items-center gap-1 border-b border-line px-2.5 py-2' });
      const bulk = h('div', { class: 'flex min-h-10 items-center gap-2 bg-tint px-3.5 py-1.5' });
      const listEl = h('div', { class: 'scroll fill', role: 'list' });
      const count = h('div', { class: 'flex justify-between border-t border-line px-3.5 py-1.5 text-[11.5px] text-dim' });
      const interval = h('input', { class: 'input sm !w-16', type: 'number', min: 1, value: ui.interval, 'aria-label': 'minutos entre envios', oninput: (e) => (ui.interval = Math.max(1, +e.target.value || 1)) });
      const listName = h('input', { class: 'input sm', type: 'text', value: ui.list, placeholder: 'Nome da lista (opcional)', 'aria-label': 'Nome da lista', oninput: (e) => (ui.list = e.target.value) });
      const sendButtons = h('div', { class: 'flex gap-2' });
      const sendBox = h('div', { class: 'flex flex-col gap-2 border-t border-line px-3.5 py-2.5' },
        h('div', { class: 'flex items-center gap-2' }, R.seg([['whatsapp', 'WhatsApp'], ['email', 'E-mail']], ui.channel, (k) => (ui.channel = k)).el, h('span', {}, 'um a cada'), interval, h('span', {}, 'min')),
        listName, sendButtons);
      const left = h('section', { class: 'card flush w-[430px] max-w-[34%] flex-none' }, tabsHost, bulk, listEl, sendBox, count);

      // ---------- detalhe e lateral ----------
      const detail = h('section', { class: 'card scroll flex min-w-0 flex-1 flex-col gap-3.5 !px-[18px] !py-4' });
      const campCount = h('span', { class: 'chip' }, '0');
      const camps = h('div', { class: 'scroll mt-2.5 flex flex-col gap-2.5' });
      const log = h('div', { class: 'term-body compact !text-[11px]' });
      const logFull = h('pre', {}, '');
      const back = h('div', { class: 'drawer-back', onclick: closeLog });
      const drawer = h('div', { class: 'drawer', role: 'dialog', 'aria-label': 'Log do bot' }, h('div', { class: 'flex items-center gap-3' }, h('b', { class: 'grow' }, 'Log do bot'), R.btn('Fechar', closeLog, { icon: 'close' })), logFull);
      document.body.append(back, drawer);
      function openLog() { back.classList.add('on'); drawer.classList.add('on'); logFull.scrollTop = logFull.scrollHeight; }
      function closeLog() { back.classList.remove('on'); drawer.classList.remove('on'); }
      const side = h('aside', { class: 'col w-[320px] max-w-[26%] flex-none' },
        R.fold(h('div', { class: 'card flex max-h-[55%] flex-col' }, h('div', { class: 'flex items-center justify-between gap-2' }, h('span', { class: 'lbl grow' }, 'Campanhas'), campCount), camps), 'prospect.campanhas'),
        R.fold(h('div', { class: 'card flush fill' }, h('div', { class: 'card-head' }, h('span', { class: 'lbl grow' }, 'Log do bot'), R.btn('completo', openLog, { small: true })), log), 'prospect.log'));

      R.fold(search, 'prospect.busca');
      const el = h('div', { class: 'screen fit' }, head.el, search, h('div', { class: 'md' }, left, R.sideHandle(left, 'prospect.lista', 'lista', true, 'detalhe'), detail, R.sideHandle(side, 'prospect.lado', 'campanhas e log', false, 'detalhe'), side));

      const call = (args) => R.rpc('prospect_do', { args });
      const act = async (args, ok) => {
        try { await call(args); if (ok) R.toast(ok, 'ok'); setTimeout(load, 300); } catch (e) { R.toast(e.message, 'err'); }
      };
      const tab = () => TABS.find((t) => t[0] === ui.tab);
      const leadsOf = (t) => (data ? data.leads.filter((l) => l.mode === ui.mode && t[2].includes(l.status)) : []);
      const current = () => leadsOf(tab()).find((l) => l.id === ui.current);
      const phoneChip = (l) => l.phone && R.chip(l.phone, 'warn', { class: 'chip warn mono' });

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
        const pick = (label, value, options, onchange, width) => {
          const s = h('select', { class: 'input sm', style: { width }, 'aria-label': label, onchange: (e) => onchange(e.target.value) }, options.map(([v, text]) => h('option', { value: v }, text)));
          s.value = value;
          return s;
        };
        return [
          pick('Estado', ui.estado, ui.states.map((s) => [s.uf, s.name]), (uf) => { ui.cidade = ''; ui.cities = []; loadPlaces(uf); drawSearch(); }, '170px'),
          pick('Cidade', ui.cidade || '', [['', 'Estado inteiro'], ...ui.cities.map((c) => [c, c])], (c) => (ui.cidade = c), '200px'),
        ];
      }

      const doSearch = () => data && act(['search', '--mode', ui.mode, '--ramo', ui.ramo, `--cidade=${ui.cidade || ''}`, `--estado=${ui.estadoNome}`, `--uf=${ui.estado}`], 'Busca iniciada, os resultados aparecem em "Revisar"');

      function drawSearch() {
        const who = R.seg(Object.entries(WHO).map(([k, [title]]) => [k, title]), ui.mode, (k) => { ui.mode = k; ui.tab = 'revisar'; ui.marked.clear(); ui.current = null; drawSearch(); draw(); });
        who.el.title = WHO[ui.mode][1];
        search.replaceChildren(h('span', { class: 'lbl' }, '1 · Quem você procura'), who.el,
          h('div', { class: 'flex min-w-[380px] flex-1 flex-wrap items-center gap-1.5' },
            ui.mode !== 'servicos' && data.ramos.map((r) => h('button', { class: 'chip !h-[26px] !px-2.5' + (ui.ramo === r ? ' acc' : ''), 'aria-pressed': ui.ramo === r ? 'true' : 'false', onclick: () => { ui.ramo = r; drawSearch(); } }, RAMO[r] || r)),
            ui.mode !== 'bairro' && placeSelects()),
          last, R.btn('Buscar empresas', doSearch, { icon: 'search', tone: 'primary', kbd: 'b' }));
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
        if (!ids.length) return;
        // o cursor passa para o próximo que fica na lista
        const leads = leadsOf(tab());
        const at = leads.findIndex((l) => l.id === ui.current);
        if (ids.includes(ui.current)) {
          const next = leads.slice(at + 1).concat(leads.slice(0, at).reverse()).find((l) => !ids.includes(l.id));
          ui.current = next ? next.id : null;
        }
        ids.forEach((id) => ui.marked.delete(id));
        act(['status', status, ...ids], ok);
      }
      // marcados, ou só o selecionado
      const targets = () => {
        const marked = leadsOf(tab()).filter((l) => ui.marked.has(l.id)).map((l) => l.id);
        return marked.length ? marked : current() ? [ui.current] : [];
      };

      function select(id, scroll) {
        ui.current = id;
        draw();
        if (scroll) listEl.querySelector('.lr.sel')?.scrollIntoView({ block: 'nearest' });
      }

      function leadRow(l) {
        const check = h('input', { type: 'checkbox', 'aria-label': 'Selecionar ' + l.name, checked: ui.marked.has(l.id), onclick: (e) => { e.stopPropagation(); e.target.checked ? ui.marked.add(l.id) : ui.marked.delete(l.id); draw(); } });
        return h('div', { class: 'lr tall click !min-h-[60px]' + (l.id === ui.current ? ' sel' : ''), role: 'listitem', tabindex: '0', onclick: () => select(l.id) },
          check,
          h('div', { class: 'main' }, h('b', {}, l.name), h('div', { class: 'sub' }, l.address || 'endereço não informado')),
          h('div', { class: 'flex flex-col items-end gap-1' }, phoneChip(l), l.email && R.chip('e-mail', 'ok'), l.status === 'falhou' && R.chip('falhou', 'bad')));
      }

      function drawDetail() {
        const l = current();
        if (!l) {
          detail.replaceChildren(R.empty('users', 'Nenhum lead selecionado', tab()[3]));
          return;
        }
        const buttons = ui.tab === 'revisar'
          ? [R.btn('Descartar', () => setStatus([l.id], 'recusado'), { tone: 'danger', kbd: 'd' }), R.btn('Aprovar', () => setStatus([l.id], 'aprovado', 'Aprovado'), { tone: 'primary', kbd: 'a' })]
          : ui.tab === 'recusados' ? [R.btn('Recuperar', () => setStatus([l.id], 'novo'))]
          : ui.tab === 'fila' ? [R.btn('Tirar da fila', () => setStatus([l.id], 'novo'))] : [];
        const link = (v) => v && h('button', { class: 'mono select-text text-left break-all text-info', onclick: () => R.open(/^https?:/.test(v) ? v : 'https://' + v) }, v);
        const text = (v, mono) => v && h('span', { class: 'select-text break-words' + (mono ? ' mono' : '') }, v);
        const fields = [['Sobre', text(l.description)], ['Telefone', text(l.phone, true)], ['E-mail', text(l.email, true)], ['Site', link(l.site)], ['Mapa', link(l.map)], ['Achado em', text(l.found, true)], ['Enviado em', text(l.sent_on, true)]];
        detail.replaceChildren(
          h('div', { class: 'flex flex-wrap items-start justify-between gap-3' },
            h('div', { class: 'min-w-0' }, h('div', { class: 'lbl' }, 'Lead selecionado'), h('div', { class: 'mt-1 select-text text-xl font-semibold' }, l.name), h('div', { class: 'mt-0.5 select-text text-dim' }, l.address)),
            h('div', { class: 'flex gap-2' }, buttons)),
          h('div', { class: 'flex flex-wrap gap-2' }, l.kind && R.chip(l.kind), phoneChip(l), l.email && R.chip('e-mail', 'ok'), l.status === 'falhou' && R.chip('falhou', 'bad')),
          h('div', { class: 'grid grid-cols-[110px_minmax(0,1fr)] gap-x-3 gap-y-2.5 rounded-[10px] bg-inset px-3.5 py-3' },
            fields.filter(([, v]) => v).map(([k, v]) => [h('span', { class: 'lbl pt-0.5' }, k), h('span', {}, v)])),
          h('div', { class: 'mt-auto flex items-center gap-2 text-[11.5px] text-dim' }, icon('shield', 14), 'Aprovar só move o lead para “Prontos”. O envio é um passo separado.'));
      }

      function draw() {
        if (!data) return;
        const [novos, prontos, enviados] = TABS.slice(0, 3).map((t) => leadsOf(t).length);
        const step = (n, label, tone) => h('span', { class: 'chip ' + tone }, h('b', {}, n), label);
        funnel.replaceChildren(step(novos, 'para revisar', 'warn'), h('span', { class: 'text-dim' }, '→'), step(prontos, prontos === 1 ? 'pronto' : 'prontos', 'info'), h('span', { class: 'text-dim' }, '→'), step(enviados, enviados === 1 ? 'enviado' : 'enviados', 'ok'));

        const leads = leadsOf(tab());
        if (!current()) ui.current = leads.length ? leads[0].id : null;
        tabsHost.replaceChildren(h('span', { class: 'lbl mr-1.5' }, '2 · Escolha'),
          R.seg(TABS.map((t) => [t[0], `${t[1]} ${leadsOf(t).length}`]), ui.tab, (k) => { ui.tab = k; ui.marked.clear(); ui.current = null; draw(); }).el);

        const ids = leads.filter((l) => ui.marked.has(l.id)).map((l) => l.id);
        const all = leads.length > 0 && ids.length === leads.length;
        bulk.replaceChildren(...[
          h('label', { class: 'flex flex-1 items-center gap-2' },
            h('input', { type: 'checkbox', checked: all, disabled: !leads.length, onclick: () => { leads.forEach((l) => (all ? ui.marked.delete(l.id) : ui.marked.add(l.id))); draw(); } }),
            ids.length ? `${ids.length} selecionado(s)` : 'Selecionar todos'),
          ui.tab === 'revisar' && R.btn('Aprovar', () => setStatus(ids, 'aprovado', 'Aprovados'), { small: true, tone: 'ok', disabled: !ids.length }),
          ui.tab === 'revisar' && R.btn('Descartar', () => setStatus(ids, 'recusado'), { small: true, tone: 'danger', disabled: !ids.length }),
          ui.tab === 'recusados' && R.btn('Recuperar', () => setStatus(ids, 'novo'), { small: true, disabled: !ids.length }),
        ].filter(Boolean));

        const keep = listEl.scrollTop;
        listEl.replaceChildren(...(leads.length ? leads.map(leadRow) : [h('div', { class: 'empty' }, tab()[3])]));
        listEl.scrollTop = keep;
        count.replaceChildren(h('span', {}, `${leads.length} ${leads.length === 1 ? 'lead' : 'leads'}`), h('span', {}, R.kbd('j'), ' ', R.kbd('k'), ' navegar'));

        sendBox.style.display = ui.tab === 'fila' && leads.length ? '' : 'none';
        sendButtons.replaceChildren(R.btn('Só guardar', () => send(false)), h('div', { class: 'grow' }), R.btn(`Começar envio (${ids.length || leads.length})`, () => send(true), { icon: 'play', tone: 'primary' }));

        const groups = Object.entries(data.groups);
        campCount.textContent = groups.length;
        camps.replaceChildren(...(groups.length ? groups.map(([name, g]) => h('div', { class: 'rounded-[10px] bg-inset px-3 py-2.5' },
          h('div', { class: 'flex items-center gap-2' }, h('b', { class: 'cut grow' }, name), g.running && R.chip('enviando', 'ok')),
          h('div', { class: 'mt-0.5 mb-2 text-[11.5px] text-dim' }, `${g.ids.length} contato(s) · ${g.channel === 'email' ? 'E-mail' : 'WhatsApp'} · um a cada ${g.interval} min`),
          h('div', { class: 'flex gap-1.5' },
            R.btn(g.running ? 'Pausar' : 'Começar', () => act([g.running ? 'stop' : 'run', name]), { small: true, tone: g.running ? 'danger' : 'primary' }),
            R.btn('Excluir', () => act(['delete', name]), { small: true })))) : [h('div', { class: 'text-dim' }, 'Nenhuma lista de envio ainda.')]));

        drawDetail();
      }

      async function load() {
        try {
          const d = await R.rpc('prospect');
          if (!alive) return;
          const first = !data;
          const key = JSON.stringify([d.leads, d.groups]);
          data = d;
          if (first) drawSearch();
          if (key !== seen) { seen = key; draw(); }
          last.textContent = 'bot · ' + (d.log[d.log.length - 1] || 'parado');
          last.title = last.textContent;
          const text = d.log.join('\n');
          if (log._text !== text) {
            log._text = text;
            log.replaceChildren(...d.log.slice(-14).map(R.logLine));
            logFull.textContent = text || '(sem saída ainda)';
            log.scrollTop = log.scrollHeight;
          }
        } catch (e) { R.toast(e.message, 'err'); }
      }
      detail.replaceChildren(R.skeleton());
      load();
      const timer = setInterval(() => { if (!R.paused()) load(); }, 2000);

      function move(delta) {
        const leads = leadsOf(tab());
        if (!leads.length) return;
        const i = leads.findIndex((l) => l.id === ui.current);
        select(leads[Math.max(0, Math.min(leads.length - 1, i + delta))].id, true);
      }

      return {
        el,
        keys: [['j k', 'navegar'], ['a', 'aprovar'], ['d', 'descartar'], ['Espaço', 'marcar'], ['b', 'buscar empresas'], ['p', 'painel']],
        onKey: (e) => {
          if (e.ctrlKey) return false;
          const review = ui.tab === 'revisar';
          if (e.key === 'j' || e.key === 'ArrowDown') move(1);
          else if (e.key === 'k' || e.key === 'ArrowUp') move(-1);
          else if (e.key === 'a' && review) setStatus(targets(), 'aprovado', 'Aprovado');
          // `x` é a tecla de descartar do TUI: vale aqui também
          else if ((e.key === 'd' || e.key === 'x') && review) setStatus(targets(), 'recusado');
          else if (e.key === ' ' && current()) { ui.marked.delete(ui.current) || ui.marked.add(ui.current); draw(); }
          else if (e.key === 'b') doSearch();
          else if (e.key === 'Escape') closeLog();
          else return false;
          return true;
        },
        destroy: () => {
          alive = false;
          clearInterval(timer);
          back.remove();
          drawer.remove();
        },
      };
    },
  };
})();
