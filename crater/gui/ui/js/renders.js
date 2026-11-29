// RENDERS: jobs de GPU do re-motion (somente leitura): ativos, histórico, etapas, processos e log ao vivo
(() => {
  const { h, icon } = R;
  const PH = { running: ['acc', 'rodando'], resident: ['ok', 'residente'], done: ['ok', 'ok'], failed: ['bad', 'falhou'], abandoned: ['warn', 'abandonado'] };
  const dur = (s) => (s == null ? '—' : s < 60 ? `${s}s` : s < 3600 ? `${Math.floor(s / 60)}m${String(s % 60).padStart(2, '0')}` : `${Math.floor(s / 3600)}h${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}`);

  R.sections.renders = {
    render() {
      const banner = h('div');
      const active = h('div', { class: 'grid g2' });
      const hist = h('div');
      let pollLog = () => {};
      const logPre = h('pre', {}, '');
      const dTitle = h('h2', { style: { fontSize: '18px' } }, '');
      const procs = h('div', { class: 'kv', style: { marginBottom: '10px' } });
      const back = h('div', { class: 'drawer-back' });
      const drawer = h('div', { class: 'drawer' }, h('div', { style: { display: 'flex', alignItems: 'center', gap: '12px' } }, h('div', { style: { flex: 1 } }, h('div', { class: 'eyebrow' }, 'job'), dTitle), h('button', { class: 'btn sm', onclick: closeD }, icon('close', 16), 'Fechar')), procs, logPre);
      back.addEventListener('click', closeD);
      document.body.append(back, drawer);
      let openJob = null;
      function closeD() { openJob = null; back.classList.remove('on'); drawer.classList.remove('on'); }
      function open(j) { openJob = j; dTitle.textContent = `${j.brand} · ${j.slug}`; logPre.textContent = ''; back.classList.add('on'); drawer.classList.add('on'); pollLog(); }
      pollLog = async () => {
        if (!openJob) return;
        const [lines, groups] = await Promise.all([R.rpc('renders_log', { id: openJob.id }), openJob.pid > 0 ? R.rpc('renders_procs', { pid: openJob.pid }) : []]).catch(() => [[], []]);
        const stick = logPre.scrollTop + logPre.clientHeight >= logPre.scrollHeight - 30;
        logPre.textContent = lines.join('\n') || '(sem log)';
        if (stick) logPre.scrollTop = logPre.scrollHeight;
        procs.replaceChildren(...groups.flatMap((g) => [h('span', {}, g.count > 1 ? `${g.name} ×${g.count}` : g.name), h('span', { class: 'mono' }, `${g.rss_mb} MB`)]));
      };

      let mode = R.mode.get();
      function lrow(j, now) {
        const [cls, label] = PH[j.phase];
        const pct = j.progress == null ? (j.step_total ? (j.step_n / j.step_total) * 100 : 0) : j.progress * 100;
        return h('div', { class: 'lrow hoverable', onclick: () => open(j) }, h('span', { class: 'chip ' + cls }, label), h('b', { class: 'l-main' }, `${j.brand} · ${j.slug}`), h('span', { class: 'l-sub' }, j.step || '—'),
          h('div', { class: 'bar l-bar' }, h('i', { style: { width: Math.min(100, pct) + '%' } })), h('span', { class: 'meta' }, j.eta ? `~${dur(j.eta)}` : dur((j.finished || now) - j.started)));
      }
      function card(j, now) {
        const [cls, label] = PH[j.phase];
        const pct = j.progress == null ? (j.step_total ? (j.step_n / j.step_total) * 100 : 0) : j.progress * 100;
        return h('div', { class: 'card job hover', onclick: () => open(j) },
          h('div', {}, h('b', {}, `${j.brand} · ${j.slug}`), h('div', { style: { color: 'var(--dim)', fontSize: '12px' } }, `${j.kind}${j.gpu ? ' · GPU' : ''} · ${j.step || '—'} ${j.step_total ? `(${j.step_n}/${j.step_total})` : ''}`)),
          h('div', { style: { textAlign: 'right' } }, h('span', { class: 'chip ' + cls }, label), h('div', { style: { color: 'var(--dim)', fontSize: '11.5px', marginTop: '4px' } }, j.eta ? `falta ~${dur(j.eta)}` : dur((j.finished || now) - j.started))),
          h('div', { class: 'prog bar' }, h('i', { style: { width: Math.min(100, pct) + '%' } })),
          j.detail && h('div', { class: 'prog', style: { color: 'var(--subtle)', fontSize: '12px' } }, j.detail));
      }

      async function update() {
        const d = await R.rpc('renders');
        banner.replaceChildren(...(d.vram_conflict ? [h('div', { class: 'warn-banner' }, icon('alert', 16), ' O servidor de prévia de voz (~4 GB de VRAM) está ligado junto com outro job de GPU.')] : []));
        const act = d.jobs.filter((j) => ['running', 'resident'].includes(j.phase));
        const old = d.jobs.filter((j) => !['running', 'resident'].includes(j.phase));
        active.className = mode === 'list' && act.length ? 'llist' : 'grid g2';
        active.replaceChildren(...(act.length ? act.map((j) => (mode === 'list' ? lrow(j, d.now) : card(j, d.now))) : [h('div', { class: 'card empty', style: { gridColumn: '1/-1', padding: '30px' } }, d.dir_exists ? 'nada rodando agora' : 'pasta de jobs ainda não existe')]));
        hist.replaceChildren(h('table', { class: 't' }, h('tr', {}, h('th', {}, 'Marca'), h('th', {}, 'Job'), h('th', {}, 'Tipo'), h('th', {}, 'Status'), h('th', {}, 'Duração'), h('th', {}, 'Quando')),
          old.map((j) => h('tr', { class: 'click', onclick: () => open(j) }, h('td', {}, j.brand), h('td', {}, j.slug), h('td', {}, j.kind), h('td', {}, h('span', { class: 'chip ' + PH[j.phase][0] }, PH[j.phase][1])), h('td', { class: 'mono' }, dur((j.finished || j.updated) - j.started)), h('td', {}, 'há ' + R.ago(j.finished || j.updated, d.now))))));
      }
      const stop = R.poll(async () => { await update(); await pollLog(); }, 2);
      const modeSeg = R.mode.seg((k) => { mode = k; update(); });
      const el = h('div', {}, banner, h('div', { style: { display: 'flex', alignItems: 'center', marginBottom: '10px' } }, h('h3', { style: { margin: 0, flex: 1 } }, 'Ativos'), modeSeg.el), active, h('div', { class: 'card', style: { marginTop: '16px' } }, h('h3', {}, 'Histórico'), hist));
      return { el, destroy: () => { stop(); back.remove(); drawer.remove(); } };
    },
  };
})();
