// CONFIGURAÇÕES: o que vale para os dois lados (settings.toml, igual à tela CONFIG do TUI), o Zebar do Windows e as opções
// da janela (host.json, só existem na GUI).
(() => {
  const { h, icon } = R;

  const OS_NAME = { windows: 'o Windows', linux: 'o sistema' };

  R.views.settings = {
    label: 'Config',
    icon: 'gear',
    render() {
      const root = h('div', { class: 'set-wrap' });
      const head = h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Configurações'), h('p', {}, 'o que vale no TUI e na GUI, mais as opções da janela')), h('div', { class: 'grow' }));
      let shared = null;
      let zebar = null;
      let mic = null;
      let hostSt = R.hostState;

      // um interruptor com resposta imediata: vira na hora e volta se o backend recusar
      const toggle = (get, set) => {
        const b = h('button', { class: 'switch' + (get() ? ' on' : '') });
        b.addEventListener('click', async () => {
          const next = !b.classList.contains('on');
          b.classList.toggle('on', next);
          b.classList.add('busy');
          try { await set(next); } catch (e) { b.classList.toggle('on', !next); R.toast(e.message, 'err'); }
          b.classList.remove('busy');
        });
        b.sync = () => b.classList.toggle('on', !!get());
        return b;
      };
      const row = (ico, title, sub, control, tag) =>
        h('div', { class: 'set-row' }, h('div', { class: 'set-ico' }, icon(ico, 18)), h('div', { class: 'set-main' }, h('b', {}, title, tag && h('i', { class: 'tag' }, tag)), h('span', {}, sub)), control);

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
        for (const [k, r] of Object.entries(hostRows)) {
          r.sw.sync();
          r.row.classList.toggle('off', r.blocked ? r.blocked() : false);
        }
      }

      function build() {
        const g1 = h('div', { class: 'set-group rise', style: { animationDelay: '60ms' } }, h('div', { class: 'eyebrow' }, 'TUI e GUI'));
        const card1 = h('div', { class: 'set-card' });
        const swAnim = toggle(() => shared.values.animacoes, (v) => saveShared('animacoes', v));
        card1.append(row('bolt', 'Animações', 'transições entre telas e movimento da interface', swAnim));
        const choices = h('div', { class: 'set-choices' }, shared.screens.map((s) => h('button', {
          class: s.key === shared.values.inicio ? 'on' : '', 'data-k': s.key,
          onclick: async (e) => {
            try { await saveShared('inicio', s.key); choices.querySelectorAll('button').forEach((b) => b.classList.toggle('on', b.dataset.k === s.key)); } catch (er) { R.toast(er.message, 'err'); }
          },
        }, s.label)));
        card1.append(row('home', 'Tela inicial', 'onde o regolith abre (no TUI a linha de comando ainda vence)', choices));
        const swMini = toggle(() => shared.values.mini, async (v) => { const d = await saveShared('mini', v); if (d.aviso) R.toast(d.aviso.msg, d.aviso.ok ? 'ok' : 'err'); });
        card1.append(row('terminal', 'Painel mini', 'painel lateral nas janelas do tmux; desligado, não volta com o tmux', swMini));
        if (zebar && zebar.available) {
          const swZ = toggle(() => zebar.enabled, async (v) => { zebar = (await R.rpc('zebar_set', { on: v }, 20000)); R.toast(v ? 'Zebar ligado' : 'Zebar desligado — a barra do Windows voltou', 'ok'); });
          card1.append(row('window', 'Zebar', 'a sidebar do Windows; desligada, a barra de tarefas nativa volta e o regolith lembra a escolha', swZ));
        }
        if (mic && mic.available) {
          const swM = toggle(() => mic.enabled, async (v) => { mic = await R.rpc('mic_set', { on: v }); R.toast(v ? 'Microfone sempre ligado' : 'Microfone só com /ouvir', 'ok'); });
          card1.append(row('bolt', 'Microfone', 'sempre ouvindo no Claude: record dita, finish envia (usa a placa)', swM));
        }
        g1.append(card1);

        const g2 = h('div', { class: 'set-group rise', style: { animationDelay: '120ms' } }, h('div', { class: 'eyebrow' }, 'Janela (só GUI)'));
        const card2 = h('div', { class: 'set-card' });
        const os = OS_NAME[(hostSt && hostSt.os) || 'windows'];
        const hostRow = (key, ico, title, sub, opts = {}) => {
          const sw = toggle(() => hostSt && hostSt[key], saveHost(key));
          const r = row(ico, title, sub, sw, opts.tag);
          hostRows[key] = { row: r, sw, blocked: opts.blocked };
          card2.append(r);
        };
        const noTray = () => !(hostSt && hostSt.caps && hostSt.caps.tray);
        hostRow('autostart', 'power', `Iniciar com ${os}`, 'abre o regolith sozinho quando você entra');
        hostRow('background', 'moon', 'Manter em segundo plano', noTray() ? 'indisponível aqui: este sistema não tem a bandeja que a janela usa' : 'fechar a janela só a esconde; o regolith fica na bandeja (clique no ícone para abrir)', { blocked: noTray });
        hostRow('start_hidden', 'moon', 'Abrir escondida na bandeja', 'ao iniciar com o sistema, sem mostrar a janela', { blocked: () => noTray() || !hostSt.background });
        hostRow('on_top', 'pin', 'Sempre no topo', 'a janela fica acima das outras');
        hostRow('pause_hidden', 'pause', 'Pausar quando oculta', 'minimizada ou na bandeja, as telas param de atualizar (poupa CPU e o WSL)');
        card2.append(h('div', { class: 'set-row' }, h('div', { class: 'set-ico' }, icon('list', 18)), h('div', { class: 'set-main' }, h('b', {}, 'Exibição das listas'), h('span', {}, 'Lista ou Info em todas as telas com coleções')), R.mode.seg(() => {}).el));
        g2.append(card2);

        // grupo > modo > sistema; ligado = aparece nas listas
        const g3 = h('div', { class: 'set-group rise', style: { animationDelay: '150ms' } }, h('div', { class: 'eyebrow' }, 'Sistemas nas listas (ocultar não apaga nem para nada)'));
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
        const cards = [...new Set(all.map((s) => s.grupo))].map((grupo) => {
          const mine = all.filter((s) => s.grupo === grupo);
          const card = h('div', { class: 'set-card' });
          card.append(row('server', grupo, 'o grupo inteiro', toggle(() => mine.some((s) => !hidden(s)), (v) => setSystems(mine, v))));
          for (const modo of [...new Set(mine.map((s) => s.modo))]) {
            const here = mine.filter((s) => s.modo === modo);
            card.append(row('bolt', modo, `tudo de ${grupo} em ${modo}`, toggle(() => here.some((s) => !hidden(s)), (v) => setSystems(here, v))));
            for (const s of here) {
              const r = row('list', s.name, s.id, toggle(() => !hidden(s), (v) => setSystems([s], v)));
              r.classList.toggle('off', hidden(s));
              r.classList.add('pl-12');
              card.append(r);
            }
          }
          return card;
        });
        g3.append(h('div', { class: 'flex flex-col gap-3' }, cards));

        // abas do trilho (e da faixa do TUI): mostrar, ocultar e reordenar
        const g4 = h('div', { class: 'set-group rise', style: { animationDelay: '165ms' } }, h('div', { class: 'eyebrow' }, 'Abas (mostrar, ocultar e reordenar)'));
        const card4 = h('div', { class: 'set-card' });
        const move = async (alvo, delta) => { try { await saveShared('mover_aba', { alvo, delta }); build(); } catch (e) { R.toast(e.message, 'err'); } };
        for (const k of shared.order) {
          const label = (shared.tabs.find((t) => t.key === k) || {}).label || k;
          const sw = toggle(() => !shared.values.abas_ocultas.includes(k), (v) => saveShared('aba', { alvo: k, oculto: !v }));
          card4.append(row('list', label, k, h('div', { style: { display: 'flex', gap: '8px', alignItems: 'center' } },
            h('button', { class: 'btn sm', title: 'subir', onclick: () => move(k, -1) }, '↑'),
            h('button', { class: 'btn sm', title: 'descer', onclick: () => move(k, 1) }, '↓'), sw)));
        }
        g4.append(card4);

        const foot = h('div', { class: 'set-foot rise', style: { animationDelay: '180ms' } }, `Arquivo compartilhado: ${shared.file}`);
        root.replaceChildren(head, g1, g4, g3, g2, foot);
        refreshHost();
      }

      const offHost = R.on('host', ({ state }) => {
        const first = !hostSt;
        hostSt = state;
        if (shared) first ? build() : refreshHost(); // o estado da janela chegou depois da tela: redesenha com os textos certos
      });
      R.host('host');
      R.rpc('settings', {}, 25000).then((d) => { shared = d; zebar = d.zebar; mic = d.mic; R.applySettings(d.values); build(); }).catch((e) => {
        root.replaceChildren(head, h('div', { class: 'err' }, e.message));
      });
      root.append(head);
      return { el: root, destroy: offHost };
    },
  };
})();
