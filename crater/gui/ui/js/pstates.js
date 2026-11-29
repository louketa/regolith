// P-STATES: como a GPU está sendo gerenciada (estado atual, tempo em cada degrau, quem manda, trocas recentes).
// Tudo vem pronto do `regolith-api` (`pstates`, o mesmo relatório do TUI); aqui só desenha.
(() => {
  const { h, icon } = R;
  const TONE = { ok: 'ok', warn: 'warn', bad: 'bad' };
  const ONOFF = (v) => (v == null ? '—' : v ? 'ligado' : 'desligado');

  // mesmo formato do TUI (`fmt_dur` em mod-gpu/src/pstates/model.rs)
  function dur(secs) {
    const s = Math.max(0, Math.round(secs));
    if (s < 60) return `${s} s`;
    if (s < 3600) return `${Math.floor(s / 60)} min ${String(s % 60).padStart(2, '0')} s`;
    return `${Math.floor(s / 3600)} h ${String(Math.floor((s % 3600) / 60)).padStart(2, '0')} min`;
  }

  R.sections.pstates = {
    render() {
      const badge = h('span', { class: 'ps-badge' }, 'P–');
      const title = h('b', { class: 'ps-title' }, '…');
      const since = h('span', { style: { color: 'var(--dim)' } });
      const why = h('p', { class: 'ps-why' });
      const clocks = h('div', { class: 'ps-clocks' });
      const limits = h('div', { class: 'ps-limits' });
      const now = h('div', { class: 'card' }, h('h3', {}, 'Agora'),
        h('div', { class: 'ps-head' }, badge, h('div', {}, title, since)), why, clocks, limits);

      const ladder = h('div', { class: 'ps-ladder' });
      const tracked = h('span', { style: { color: 'var(--dim)', fontSize: '12px' } });
      const ladderCard = h('div', { class: 'card' },
        h('div', { style: { display: 'flex', alignItems: 'baseline', gap: '10px', marginBottom: '10px' } }, h('h3', { style: { margin: 0, flex: 1 } }, 'Degraus'), tracked), ladder);

      const who = h('div', { class: 'ps-who' });
      const hint = h('div', { class: 'ps-hint' });
      const kv = h('div', { class: 'kv' });
      const whoCard = h('div', { class: 'card' }, h('h3', {}, 'Quem manda'), who, kv, hint);

      const trans = h('div', { class: 'logbox ps-trans' });
      const transCard = h('div', { class: 'card' }, h('h3', {}, 'Trocas recentes'), trans);

      const statusChip = h('span', { class: 'chip' }, '…');
      const head = h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'P-states'), h('p', {}, 'RTX · como a GPU está sendo gerenciada, usada e limitada')), h('div', { class: 'grow' }), statusChip);
      const col = (...c) => h('div', { style: { display: 'flex', flexDirection: 'column', gap: '16px' } }, ...c);
      const root = h('div', {}, head, R.stagger(h('div', { class: 'gpu-grid' }, col(now, ladderCard), col(whoCard, transCard)), 90));

      const clk = (label, v, max, unit) => h('div', { class: 'ps-clk' },
        h('div', { class: 'ps-clk-top' }, h('span', { class: 'eyebrow' }, label), h('span', { class: 'mono' }, max ? `${v} / ${max} ${unit}` : `${v} ${unit}`)),
        h('div', { class: 'bar' }, h('i', { style: { width: Math.min(100, max ? (v / max) * 100 : 0) + '%' } })));

      function update(r) {
        const dae = { online: ['ok', 'daemon online'], observe: ['warn', 'só observando'], offline: ['bad', 'daemon offline'] }[r.management.daemon] || ['bad', 'daemon offline'];
        statusChip.className = 'chip ' + dae[0];
        statusChip.textContent = r.wsl ? dae[1] : 'fora do WSL';

        const c = r.current;
        if (c) {
          badge.textContent = c.pstate;
          badge.className = 'ps-badge ' + (TONE[c.tone] || '');
          title.textContent = c.title;
          since.textContent = ` · há ${dur(c.since_secs)}`;
          why.textContent = c.why;
        } else {
          badge.textContent = 'P–'; badge.className = 'ps-badge';
          title.textContent = 'sem leitura';
          since.textContent = '';
          why.textContent = 'nvidia-smi não respondeu';
        }
        const d = r.detail;
        clocks.replaceChildren(...(d ? [
          clk('núcleo', d.core, d.max_core, 'MHz'),
          clk('memória', d.mem, d.max_mem, 'MHz'),
          clk('vídeo', d.video, 0, 'MHz'),
          clk('potência', Math.round(d.watts), Math.round(d.power_limit), 'W'),
        ] : [h('div', { style: { color: 'var(--dim)' } }, 'lendo detalhes…')]));
        const act = r.reasons.filter((x) => x.active);
        limits.replaceChildren(h('span', { class: 'eyebrow' }, 'driver segura por'),
          ...(d ? (act.length ? act.map((x) => h('span', { class: 'chip warn' }, x.label)) : [h('span', { class: 'chip ok' }, 'sem limite ativo')]) : []));

        tracked.textContent = `acompanhando há ${dur(r.tracked_secs)}`;
        ladder.replaceChildren(...r.ladder.map((g) => h('div', { class: 'ps-rung' + (g.current ? ' cur' : '') },
          h('div', { class: 'ps-rung-top' },
            h('b', { class: 'mono' }, g.pstate), h('span', { class: 'ps-rung-name' }, g.title),
            h('div', { class: 'bar' }, h('i', { style: { width: g.share_pct + '%' } })),
            h('span', { class: 'mono ps-rung-pct' }, `${g.share_pct}%`), h('span', { class: 'mono ps-rung-time' }, dur(g.secs))),
          h('div', { class: 'ps-rung-sub' }, g.observed
            ? `visto: núcleo ${g.observed.core_min}-${g.observed.core_max} · memória ${g.observed.mem_min}-${g.observed.mem_max} MHz · ~${Math.round(g.observed.watts_avg)} W`
            : g.desc))));

        const m = r.management;
        who.textContent = m.explain;
        kv.replaceChildren(...[
          ['modo', m.mem_target != null ? `${m.mode} (memória ${m.mem_target} MHz)` : '—'],
          ['automático', ONOFF(m.auto)],
          ['teto de clock', m.gpu_max != null ? `${m.gpu_max} MHz` : '—'],
          ['retomada', ONOFF(m.resume)],
          ['proteção', ONOFF(m.protected)],
        ].flatMap(([k, v]) => [h('span', {}, k), h('span', {}, v)]));
        hint.replaceChildren(...(m.auto_hint ? [icon('bolt', 14), document.createTextNode(` ${m.auto_hint} (estimado)`)] : []));
        hint.style.display = m.auto_hint ? '' : 'none';

        trans.replaceChildren(...(r.transitions.length
          ? r.transitions.map((t) => h('div', {}, `há ${dur(r.now - t.at)}`.padEnd(14), h('b', {}, `${t.from} → ${t.to}`), `   núcleo ${t.core} · memória ${t.mem} MHz`))
          : [h('div', {}, 'nenhuma troca desde que a leitura começou')]));
      }

      const off = R.feed('pstates', update);
      return { el: root, destroy: off };
    },
  };
})();
