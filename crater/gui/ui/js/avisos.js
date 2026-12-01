// Avisos: os toasts dos agentes do Claude (hook cc-toast.py). Progresso ao vivo, histórico (reabre um toast
// fechado) e a config que o hook lê (`toasts.toml`). Mesmos dados do TUI, via `regolith_core::toasts`.
(() => {
  const { h, icon } = R;
  // verde = deu certo, laranja = atenção, vermelho = erro (o mesmo do toast)
  const GREEN = 'var(--x-green, var(--green))', AMBER = 'var(--x-yellow, var(--yellow))', RED = 'var(--x-red, var(--red))';
  const TONE = { trabalhando: 'var(--x-accent2)', esperando: AMBER, terminou: GREEN };
  const ICON = { trabalhando: 'refresh', esperando: 'alert', terminou: 'check' };
  const KIND = { fim: ['check', GREEN], atencao: ['alert', AMBER], erro: ['close', RED] };
  R.views.avisos = {
    label: 'Avisos',
    icon: 'bot',
    render() {
      const head = R.head('Avisos', 'toasts dos agentes do Claude · salva ao alternar');
      const agents = h('div', { class: 'llist' });
      const hist = h('div', { class: 'llist' });
      const conf = h('div');
      const card = (title, extra, body) => h('section', { class: 'card !px-4 !pt-1 !pb-2' }, h('div', { class: 'flex items-center gap-2 py-2.5' }, h('span', { class: 'lbl grow' }, title), extra), body);
      const agentsTitle = h('span', {}, 'Agentes');
      const histTitle = h('span', {}, 'Histórico');
      const clear = h('button', { class: 'btn sm', onclick: async () => { try { draw(await R.rpc('toasts_clear')); R.toast('Histórico apagado'); } catch (e) { R.toast(e.message, 'err'); } } }, icon('close', 14), 'Limpar');
      const el = h('div', { class: 'screen' }, head.el,
        card(agentsTitle, null, agents),
        h('div', { class: 'grid grid-cols-3 items-start gap-3 max-[1180px]:grid-cols-2', style: { marginTop: '12px' } },
          h('div', { style: { gridColumn: 'span 2' } }, card(histTitle, clear, hist)),
          card('Config dos toasts', null, conf)));

      const reshow = async (x) => { try { await R.rpc('toasts_reshow', { ts: x.ts }); R.toast('Toast reaberto'); } catch (e) { R.toast(e.message, 'err'); } };
      const set = async (args) => { try { draw(await R.rpc('toasts_set', args)); } catch (e) { R.toast(e.message, 'err'); } };

      function agentRow(a) {
        const tone = TONE[a.state] || 'var(--dim)';
        const pct = a.percent;
        return h('div', { class: 'lrow', style: { flexWrap: 'wrap', rowGap: '6px' } },
          h('span', { style: { color: tone } }, icon(ICON[a.state] || 'bot', 16)),
          h('b', { class: 'l-main' }, a.project || a.session),
          h('span', { class: 'l-sub', style: { color: tone } }, a.state),
          pct == null
            ? h('span', { class: 'l-sub' }, 'sem lista de tarefas')
            : h('div', { style: { display: 'flex', alignItems: 'center', gap: '10px', flex: '1', minWidth: '220px' } },
                h('div', { class: 'bar', style: { flex: '1' } }, h('i', { style: { width: pct + '%', background: tone } })),
                h('span', { class: 'mono' }, `${pct}% · ${a.done}/${a.total} · faltam ${a.total - a.done}`)),
          h('span', { class: 'l-sub mono' }, icon('clock', 12), ' ', a.elapsed),
          a.running && a.current && h('div', { class: 'l-sub', style: { flexBasis: '100%', paddingLeft: '26px' } }, '▸ ' + a.current));
      }

      function confRow(f) {
        const control = f.on != null
          ? R.toggle(f.on, f.label, () => set({ key: f.key }))
          : h('div', { style: { display: 'flex', alignItems: 'center', gap: '6px' } },
              h('button', { class: 'btn sm', onclick: () => set({ key: f.key, dir: -1 }) }, '−'),
              h('b', { class: 'mono', style: { minWidth: '34px', textAlign: 'center' } }, f.value),
              h('button', { class: 'btn sm', onclick: () => set({ key: f.key, dir: 1 }) }, '+'));
        return h('div', { class: 'set-row flex items-center gap-3 border-t border-line py-2' }, h('div', { class: 'min-w-0 flex-1 font-semibold' }, f.label), control);
      }

      let sig = '';
      function draw(d) {
        if (!d) return;
        head.sub.textContent = d.error || `toasts ${d.active ? 'ligados' : 'desligados'} · ${d.live.filter((a) => a.running).length} trabalhando`;
        agentsTitle.textContent = `Agentes · ${d.live.length}`;
        agents.replaceChildren(...(d.live.length ? d.live.map(agentRow) : [h('div', { class: 'lrow l-sub' }, 'nenhum agente registrado ainda (o hook cc-toast.py grava aqui)')]));
        const s = JSON.stringify([d.history.length, d.history[0] && d.history[0].ts, d.fields]);
        if (s === sig) return; // histórico e config só redesenham quando mudam (não perde o hover)
        sig = s;
        histTitle.textContent = `Histórico · ${d.history.length}`;
        hist.replaceChildren(...(d.history.length ? d.history.map((x) => h('div', { class: 'lrow' },
          h('span', { style: { color: KIND[x.kind] ? KIND[x.kind][1] : TONE.terminou } }, icon(KIND[x.kind] ? KIND[x.kind][0] : 'check', 15)),
          h('span', { class: 'l-sub mono' }, x.clock),
          h('b', { class: 'l-main' }, x.title),
          h('span', { class: 'l-sub' }, (x.body || '').split('\n')[0]),
          h('button', { class: 'icon-btn ok', title: 'Reabrir o toast', onclick: () => reshow(x) }, icon('external', 16)))) : [h('div', { class: 'lrow l-sub' }, 'nenhum aviso enviado ainda')]));
        conf.replaceChildren(...d.fields.map(confRow));
      }
      const stop = R.poll(async () => draw(await R.rpc('toasts')), 1);
      return { el, destroy: () => stop() };
    },
  };
})();
