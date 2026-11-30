// CONFIGURAÇÕES: o que vale para os dois lados (settings.toml, igual à tela CONFIG do TUI), o Zebar do Windows e as opções
// da janela (host.json, só existem na GUI). Três colunas; tudo salva ao alternar.
(() => {
  const { h, icon } = R;

  const OS_NAME = { windows: 'o Windows', linux: 'o sistema' };

  R.views.settings = {
    label: 'Config',
    icon: 'gear',
    render() {
      let shared = null;
      let zebar = null;
      let mic = null;
      let hostSt = R.hostState;
      let query = '';
      let focusTab = null;

      const search = R.search('Filtrar configurações', (v) => { query = v; filter(); }, '260px');
      const head = R.head('Configurações', 'o que vale no TUI e na GUI, mais as opções da janela · salva ao alternar', search.el);
      const cols = h('div', { class: 'grid grid-cols-3 items-start gap-3 max-[1180px]:grid-cols-2' });
      const foot = h('div', { class: 'text-[11.5px] text-dim' });
      const el = h('div', { class: 'screen' }, head.el, cols, foot);

      // um interruptor com resposta imediata: vira na hora e volta se o backend recusar
      const toggle = (label, get, set) => {
        const b = R.toggle(!!get(), label, async () => {
          const next = !b.classList.contains('on');
          b.set(next);
          b.classList.add('busy');
          try { await set(next); } catch (e) { b.set(!next); R.toast(e.message, 'err'); }
          b.classList.remove('busy');
        });
        b.sync = () => b.set(!!get());
        return b;
      };
      // linha: título, explicação e controle; `data-find` é o que o filtro procura
      const row = (title, sub, control, o = {}) =>
        h('div', { class: 'set-row flex items-center gap-3 border-t border-line py-2' + (o.cls || ''), 'data-find': `${title} ${sub || ''} ${o.find || ''}`.toLowerCase() },
          o.icon && h('span', { class: 'text-dim' }, icon(o.icon, 14)),
          h('div', { class: 'min-w-0 flex-1' }, h('div', { class: 'font-semibold' + (o.titleCls || '') }, title), sub && h('div', { class: 'mt-0.5 text-[11.5px] text-dim' + (o.subCls || '') }, sub)),
          control);
      const card = (title, extra, ...kids) => h('section', { class: 'card !px-4 !pt-1 !pb-2' }, h('div', { class: 'flex items-center gap-2 py-2.5' }, h('span', { class: 'lbl grow' }, title), extra), kids);

      const saveShared = async (key, value) => {
        const d = await R.rpc('settings_set', { key, value });
        shared = d;
        R.applySettings(d.values);
        zebar = d.zebar;
        mic = d.mic;
        return d;
      };
      const saveHost = (key) => (on) =>
        new Promise((resolve, reject) => {
          const off = R.on('host', ({ state, err }) => {
            off();
            hostSt = state;
            err ? reject(new Error(err)) : resolve();
            refreshHost();
          });
          R.host(`set:${key}=${on ? 1 : 0}`);
          setTimeout(() => { off(); resolve(); }, 4000);
        });

      const hostRows = {};
      function refreshHost() {
        for (const r of Object.values(hostRows)) {
          r.sw.sync();
          const blocked = r.blocked ? r.blocked() : false;
          r.row.classList.toggle('opacity-45', blocked);
          r.sw.disabled = blocked;
        }
      }

      function filter() {
        cols.querySelectorAll('.set-row').forEach((r) => (r.style.display = !query || r.dataset.find.includes(query) ? '' : 'none'));
      }

      function general() {
        const choices = h('div', { class: 'mt-2 flex flex-wrap gap-1.5' }, shared.screens.map((s) => h('button', {
          class: 'chip !h-[26px] !px-2.5' + (s.key === shared.values.inicio ? ' acc' : ''),
          'aria-pressed': s.key === shared.values.inicio ? 'true' : 'false',
          onclick: async () => { try { await saveShared('inicio', s.key); build(); } catch (e) { R.toast(e.message, 'err'); } },
        }, s.key === 'wtf' ? 'Hoje' : s.label)));
        return card('TUI e GUI', null,
          row('Animações', 'transições entre telas e movimento da interface', toggle('Animações', () => shared.values.animacoes, (v) => saveShared('animacoes', v))),
          h('div', { class: 'set-row border-t border-line py-2.5', 'data-find': 'tela inicial onde o regolith abre' },
            h('div', { class: 'font-semibold' }, 'Tela inicial'),
            h('div', { class: 'mt-0.5 text-[11.5px] text-dim' }, 'onde o regolith abre (no TUI a linha de comando ainda vence; na GUI, Início e WTF são a Hoje)'),
            choices),
          row('Painel mini', 'painel lateral nas janelas do tmux; desligado, não volta com o tmux', toggle('Painel mini', () => shared.values.mini, async (v) => { const d = await saveShared('mini', v); if (d.aviso) R.toast(d.aviso.msg, d.aviso.ok ? 'ok' : 'err'); })),
          zebar && zebar.available && row('Zebar', 'a sidebar do Windows; desligada, a barra de tarefas nativa volta e o regolith lembra a escolha',
            toggle('Zebar', () => zebar.enabled, async (v) => { zebar = await R.rpc('zebar_set', { on: v }, 20000); R.toast(v ? 'Zebar ligado' : 'Zebar desligado — a barra do Windows voltou', 'ok'); })),
          mic && mic.available && row('Microfone', 'sempre ouvindo no Claude: record dita, finish envia (usa a placa)',
            toggle('Microfone', () => mic.enabled, async (v) => { mic = await R.rpc('mic_set', { on: v }); R.toast(v ? 'Microfone sempre ligado' : 'Microfone só com /ouvir', 'ok'); })));
      }

      function windowCard() {
        const os = OS_NAME[(hostSt && hostSt.os) || 'windows'];
        const noTray = () => !(hostSt && hostSt.caps && hostSt.caps.tray);
        const hostRow = (key, title, sub, blocked) => {
          const sw = toggle(title, () => hostSt && hostSt[key], saveHost(key));
          const r = row(title, sub, sw);
          hostRows[key] = { row: r, sw, blocked };
          return r;
        };
        return card('Janela (só GUI)', null,
          hostRow('autostart', `Iniciar com ${os}`, 'abre o regolith sozinho quando você entra'),
          hostRow('background', 'Manter em segundo plano', noTray() ? 'indisponível aqui: este sistema não tem a bandeja que a janela usa' : 'fechar a janela só a esconde; o regolith fica na bandeja (clique no ícone para abrir)', noTray),
          hostRow('start_hidden', 'Abrir escondida na bandeja', 'ao iniciar com o sistema, sem mostrar a janela', () => noTray() || !hostSt.background),
          hostRow('on_top', 'Sempre no topo', 'a janela fica acima das outras'),
          hostRow('pause_hidden', 'Pausar quando oculta', 'minimizada ou na bandeja, as telas param de atualizar (poupa CPU e o WSL)'),
          row('Exibição das listas', 'Lista ou Info em SSH, Mr Smith, Bots e Renders', R.mode.seg(() => {}).el));
      }

      async function move(key, delta) {
        focusTab = key;
        try { await saveShared('mover_aba', { alvo: key, delta }); build(); } catch (e) { R.toast(e.message, 'err'); }
      }

      function tabsCard() {
        const count = h('span', { class: 'chip' });
        const recount = () => (count.textContent = `${shared.order.filter((k) => !shared.values.abas_ocultas.includes(k)).length} de ${shared.order.length} visíveis`);
        recount();
        let dragged = null;
        const rows = shared.order.map((k, i) => {
          const label = (shared.tabs.find((t) => t.key === k) || {}).label || k;
          const sw = toggle(label, () => !shared.values.abas_ocultas.includes(k), async (v) => { await saveShared('aba', { alvo: k, oculto: !v }); recount(); });
          const r = row(label, k, h('div', { class: 'flex items-center gap-1.5' },
            R.iconBtn('arrow', `Subir ${label}`, () => move(k, -1), { small: true, tone: '-rotate-90', disabled: i === 0 }),
            R.iconBtn('arrow', `Descer ${label}`, () => move(k, 1), { small: true, tone: 'rotate-90', disabled: i === shared.order.length - 1 }),
            sw), { subCls: ' mono', cls: ' cursor-grab' });
          r.dataset.tab = k;
          r.draggable = true;
          r.addEventListener('dragstart', (e) => { dragged = i; e.dataTransfer.setData('text/plain', k); });
          r.addEventListener('dragover', (e) => e.preventDefault());
          r.addEventListener('drop', async (e) => {
            e.preventDefault();
            if (dragged == null || dragged === i) return;
            const key = shared.order[dragged];
            const step = Math.sign(i - dragged);
            // o backend move um passo por vez
            for (let n = 0; n < Math.abs(i - dragged); n++) await move(key, step);
          });
          return r;
        });
        return card('Abas · mostrar, ocultar, reordenar', count, rows);
      }

      // grupo > modo > sistema; ligado = aparece nas listas
      function systemsCard() {
        const all = shared.systems.filter((x) => x.project);
        const isHidden = (target) => shared.values.ocultos.includes(target);
        const target = (s) => `${s.project}/${s.id}`;
        const hidden = (s) => isHidden(s.project) || isHidden(target(s));
        // mostra ou oculta vários de uma vez; um "projeto inteiro" que atrapalhe é desfeito nos outros sistemas
        const setSystems = async (list, show) => {
          for (const s of list) {
            if (show && isHidden(s.project)) {
              await saveShared('ocultar', { alvo: s.project, oculto: false });
              for (const o of all.filter((x) => x.project === s.project && !list.includes(x))) await saveShared('ocultar', { alvo: target(o), oculto: true });
            }
            await saveShared('ocultar', { alvo: target(s), oculto: !show });
          }
          build();
        };
        const rows = [];
        for (const grupo of [...new Set(all.map((s) => s.grupo))]) {
          const mine = all.filter((s) => s.grupo === grupo);
          const off = mine.every(hidden);
          rows.push(row(grupo, '', toggle(grupo, () => !off, (v) => setSystems(mine, v)), { icon: 'server', titleCls: ' capitalize', find: mine.map((s) => s.name).join(' ') }));
          for (const modo of [...new Set(mine.map((s) => s.modo))]) {
            const here = mine.filter((s) => s.modo === modo);
            rows.push(row(modo, '', toggle(`${grupo} ${modo}`, () => here.some((s) => !hidden(s)), (v) => setSystems(here, v)), { icon: 'bolt', cls: ' pl-5' + (off ? ' opacity-45' : ''), find: grupo + ' ' + here.map((s) => s.name).join(' ') }));
            for (const s of here) {
              rows.push(row(s.name, '', toggle(s.name, () => !hidden(s), (v) => setSystems([s], v)), { cls: ' pl-10' + (hidden(s) ? ' opacity-45' : ''), titleCls: ' !font-normal', find: `${grupo} ${modo} ${s.id}` }));
            }
          }
        }
        return card('Sistemas nas listas e no Ctrl K', null, h('div', { class: 'pb-1 text-[11.5px] text-dim' }, 'ocultar não apaga nem para nada'), rows);
      }

      function build() {
        cols.replaceChildren(h('div', { class: 'col' }, general(), windowCard()), tabsCard(), systemsCard());
        foot.textContent = `Arquivo compartilhado: ${shared.file}`;
        refreshHost();
        filter();
        if (focusTab) cols.querySelector(`[data-tab="${focusTab}"] .switch`)?.focus();
      }

      const offHost = R.on('host', ({ state }) => {
        const first = !hostSt;
        hostSt = state;
        if (shared) first ? build() : refreshHost(); // o estado da janela chegou depois da tela: redesenha com os textos certos
      });
      R.host('host');
      cols.replaceChildren(h('div', { class: 'card' }, R.skeleton()));
      R.rpc('settings', {}, 25000).then((d) => { shared = d; zebar = d.zebar; mic = d.mic; R.applySettings(d.values); build(); }).catch((e) => {
        cols.replaceChildren(h('div', { class: 'card err col-span-full' }, e.message));
      });

      return {
        el,
        keys: [['Espaço', 'alternar'], ['Shift ↑↓', 'reordenar aba'], ['/', 'filtrar']],
        onKey: (e) => {
          if (e.ctrlKey) return false;
          if (e.key === '/') search.input.focus();
          else if (e.shiftKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
            const tab = e.target.closest?.('[data-tab]')?.dataset.tab;
            if (!tab || !shared) return false;
            move(tab, e.key === 'ArrowUp' ? -1 : 1);
          } else return false;
          return true;
        },
        destroy: offHost,
      };
    },
  };
})();
