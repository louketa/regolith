// MEGA BRAIN: o microfone no meio. Clicar abre as opções e liga o ouvido; cada opção vale no clique, no número ou na voz.
// Tudo (ouvir, casar a frase, executar, anotar) é do regolith-core::brain; aqui só se desenha.
(() => {
  const { h, icon } = R;
  const ICON = { nota: 'note', link: 'external', programa: 'window', comando: 'terminal' };
  const STATUS = { off: 'microfone desligado', loading: 'carregando o modelo…', listening: 'pode falar', hearing: 'ouvindo…' };

  R.views.brain = {
    label: 'Mega Brain',
    icon: 'mic',
    render() {
      let data = null;
      let open = false;
      let alive = true;

      const head = R.head('Mega Brain', 'fale ou clique: atalhos do computador (experimental)',
        R.btn('Editar atalhos', () => { R.studioOpen = { kind: 'atalhos', id: null }; R.go('studio'); }, { icon: 'create' }));

      const mic = h('button', { class: 'brain-mic', 'aria-label': 'Microfone', 'aria-pressed': 'false', onclick: () => toggle() }, icon('mic', 64));
      const state = h('div', { class: 'text-base font-semibold' });
      const hint = h('div', { class: 'min-h-5 text-dim' });
      const heard = h('div', { class: 'mono min-h-5 text-center text-subtle select-text' });
      const alert = h('div', { class: 'flex flex-col items-center gap-2' });
      const options = h('div', { class: 'grid w-full max-w-[760px] grid-cols-3 gap-2.5 max-[1180px]:grid-cols-2' });
      const stage = h('section', { class: 'card scroll md-main flex flex-col items-center gap-3 !py-8' }, h('div', { class: 'flex-1' }), mic, state, hint, heard, alert, options, h('div', { class: 'flex-1' }));

      // configurações e o que aconteceu
      const silence = R.seg([['30', '30 s'], ['60', '1 min'], ['300', '5 min'], ['900', '15 min']], '60', (v) => set('megabrain_silencio', +v));
      const confirmAll = R.toggle(false, 'Confirmar antes de agir', () => set('megabrain_confirmar', !confirmAll.classList.contains('on')));
      const log = h('div', { class: 'scroll fill' });
      const side = h('aside', { class: 'col w-[340px] max-w-[34%] flex-none' },
        R.fold(h('section', { class: 'card flex flex-none flex-col gap-3' },
          h('div', {}, h('span', { class: 'lbl' }, 'Configurações')),
          h('div', {}, h('div', { class: 'mb-1.5 font-semibold' }, 'Desligar o microfone após silêncio de'), silence.el),
          h('div', { class: 'flex items-center gap-3' }, h('div', { class: 'grow' }, h('div', { class: 'font-semibold' }, 'Confirmar antes de agir'), h('div', { class: 'text-[11.5px] text-dim' }, 'comandos sempre pedem')), confirmAll),
          h('button', { class: 'text-left text-[11.5px] text-info', onclick: () => { R.studioOpen = { kind: 'voz', id: 'ajustes' }; R.go('studio'); } }, 'Sensibilidade, pausa e palavra de enviar: Criar › Voz →')), 'brain.config'),
        R.fold(h('section', { class: 'card flush fill' }, h('div', { class: 'card-head' }, h('span', { class: 'lbl' }, 'O que aconteceu')), log), 'brain.log'));

      const el = h('div', { class: 'screen fit' }, head.el, h('div', { class: 'md' }, stage, R.sideHandle(side, 'brain.lado', 'configurações', false, 'microfone'), side));

      const rpc = async (cmd, args) => {
        try { update(await R.rpc(cmd, args, 20000)); } catch (e) { R.toast(e.message, 'err'); }
      };
      async function set(key, value) {
        try {
          const d = await R.rpc('settings_set', { key, value });
          R.applySettings(d.values);
          settings();
          rpc('brain');
        } catch (e) { R.toast(e.message, 'err'); }
      }
      function settings() {
        silence.set(String(R.settings.megabrain_silencio || 60));
        confirmAll.set(!!R.settings.megabrain_confirmar);
      }

      function toggle() {
        open = !open;
        rpc('brain_listen', { on: open });
      }
      const runAt = (i) => {
        const s = data && data.shortcuts[i];
        if (s) rpc('brain_run', { id: s.id });
      };

      function update(d) {
        if (!alive || !d) return;
        data = d;
        const listening = d.status !== 'off';
        mic.dataset.status = d.status;
        mic.setAttribute('aria-pressed', listening ? 'true' : 'false');
        state.textContent = d.note ? `anotando · ${d.note.lines.length} ${d.note.lines.length === 1 ? 'linha' : 'linhas'}` : STATUS[d.status];
        hint.textContent = d.unavailable || (d.note ? `diga “${d.finish_word}” para salvar a nota` : !open ? 'clique no microfone' : listening ? 'diga o nome de uma opção ou clique nela' : 'clique numa opção, ou no microfone para fechar');
        heard.textContent = d.heard ? `“${d.heard}”` : '';

        const blocks = [];
        if (d.error) blocks.push(h('div', { class: 'chip bad !h-auto !whitespace-normal py-1' }, d.error));
        if (d.busy) blocks.push(h('div', { class: 'flex flex-col items-center gap-2' }, h('div', { class: 'chip warn' }, 'o microfone está com uma sessão do Claude'),
          R.btn('Pegar o microfone', () => rpc('brain_listen', { on: true, take: true }), { icon: 'mic', tone: 'primary' })));
        if (d.pending) blocks.push(h('div', { class: 'card flex items-center gap-3 !border-accent' },
          h('b', {}, `${d.pending.nome}${d.pending.texto ? ': ' + d.pending.texto : ''}?`),
          R.btn('Cancelar', () => rpc('brain_confirm', { yes: false }), { kbd: 'n' }),
          R.btn('Confirmar', () => rpc('brain_confirm', { yes: true }), { tone: 'primary', kbd: 's' })));
        if (d.note) blocks.push(h('div', { class: 'card w-full max-w-[560px]' },
          h('div', { class: 'flex items-center gap-2' }, h('span', { class: 'lbl grow' }, 'Nota'), R.btn('Salvar e abrir', () => rpc('brain_finish'), { small: true, tone: 'primary' })),
          h('div', { class: 'mt-2 max-h-40 select-text overflow-auto whitespace-pre-wrap' }, d.note.lines.join('\n') || 'fale o que quer anotar')));
        alert.replaceChildren(...blocks);

        // as opções aparecem depois do clique no microfone
        const show = open || listening || !!d.note;
        options.style.display = show ? '' : 'none';
        const sig = JSON.stringify(d.shortcuts);
        if (options._sig !== sig) {
          options._sig = sig;
          options.replaceChildren(...d.shortcuts.map((s, i) => h('button', { class: 'card flex items-start gap-2.5 text-left hover:!border-accent', onclick: () => runAt(i) },
            h('span', { class: 'text-[var(--x-accent2)]' }, icon(ICON[s.tipo] || 'bolt', 18)),
            h('span', { class: 'min-w-0 flex-1' }, h('b', { class: 'cut' }, s.nome), h('span', { class: 'cut block text-[11.5px] text-dim' }, s.falar.length ? `“${s.falar[0]}”` : 'só no clique')),
            i < 9 && R.kbd(String(i + 1)))));
          R.stagger(options, 30);
        }
        log.replaceChildren(...(d.log.length
          ? d.log.map((e) => h('div', { class: 'lr' }, h('i', { class: 'dot ' + (e.ok ? 'ok' : '') }), h('span', { class: 'main select-text break-words' }, e.text)))
          : [h('div', { class: 'px-3.5 py-2 text-dim' }, 'nada ainda')]));
      }

      settings();
      const off = R.on('brain', update);
      rpc('brain').then(() => { if (data && data.status !== 'off') open = true; });
      R.rpc('settings').then((d) => { R.applySettings(d.values); settings(); }).catch(() => {});

      return {
        el,
        keys: [['Espaço', 'microfone'], ['1…9', 'opção'], ['s / n', 'confirmar'], ['Esc', 'desligar'], ['p', 'painel']],
        onKey: (e) => {
          if (e.ctrlKey) return false;
          if (e.key === ' ' || e.key === 'Enter') toggle();
          else if (/^[1-9]$/.test(e.key)) runAt(+e.key - 1);
          else if ((e.key === 's' || e.key === 'y') && data?.pending) rpc('brain_confirm', { yes: true });
          else if (e.key === 'n' && data?.pending) rpc('brain_confirm', { yes: false });
          else if (e.key === 'Escape' && open) toggle();
          else return false;
          return true;
        },
        // sair da aba desliga o microfone: nada fica ouvindo escondido
        destroy: () => {
          alive = false;
          off();
          R.rpc('brain_listen', { on: false }).catch(() => {});
        },
      };
    },
  };
})();
