// BOTS: projetos, bots e jobs da API de bots (mesmo cliente do TUI; token via `hub bots-login`)
(() => {
  const { h, icon } = R;
  const JOB = { done: 'ok', succeeded: 'ok', success: 'ok', failed: 'bad', error: 'bad', running: 'acc', pending: 'warn', queued: 'warn' };

  R.views.bots = {
    label: 'Bots',
    icon: 'users',
    render() {
      let sel = null;
      let env = null;
      let mode = R.mode.get();
      let lastData = null;
      const root = h('div', { class: 'screen' });
      const sub = h('p', {}, ' ');
      const envBox = h('div');
      const body = h('div');
      const back = h('div', { class: 'drawer-back' });
      const dBody = h('pre', {}, '');
      const dTitle = h('h2', { style: { fontSize: '18px' } }, '');
      const drawer = h('div', { class: 'drawer' }, h('div', { style: { display: 'flex', alignItems: 'center', gap: '12px' } }, h('div', { style: { flex: 1 } }, h('div', { class: 'eyebrow' }, 'job'), dTitle), h('button', { class: 'btn sm', onclick: closeD }, icon('close', 16), 'Fechar')), dBody);
      back.addEventListener('click', closeD);
      document.body.append(back, drawer);
      function closeD() { back.classList.remove('on'); drawer.classList.remove('on'); }

      async function detail(job) {
        try {
          const d = await R.rpc('bots_detail', { job: job.id });
          dTitle.textContent = `#${job.id} · ${job.kind}`;
          dBody.textContent = [`status: ${d.row.status}   tentativas: ${d.attempts}   worker: ${d.worker_id || '—'}`, d.row.error ? `erro: ${d.row.error}` : '', '', '--- payload ---', JSON.stringify(d.payload, null, 2), '', '--- resultado ---', JSON.stringify(d.result, null, 2), '', '--- log ---', ...(d.log_tail || [])].join('\n');
          back.classList.add('on'); drawer.classList.add('on');
        } catch (e) { R.toast(e.message, 'err'); }
      }

      function draw(d) {
        lastData = d;
        env = d.env;
        sub.textContent = `${d.projects.length} projetos · ${d.bots.length} bots · worker ${d.worker ? 'online (' + R.ago(d.worker.heartbeat_at, d.now) + ')' : 'offline'}`;
        envBox.replaceChildren(d.env.envs.length > 1 ? h('button', { class: 'btn sm', onclick: async () => { await R.rpc('bots_env'); refresh(); } }, icon('refresh', 14), 'ambiente: ' + d.env.name) : h('span', { class: 'chip' }, d.env.name));
        const projName = (b) => (d.projects.find((p) => p.id === b.project_id) || {}).name || b.project_id;
        const toggle = (b) => h('button', { class: 'switch' + (b.enabled ? ' on' : ''), onclick: async (e) => { e.stopPropagation(); try { await R.rpc('bots_toggle', { bot: b.id, enabled: !b.enabled }); refresh(); } catch (er) { R.toast(er.message, 'err'); } } });
        const runBtn = (b) => h('button', { class: 'btn sm', onclick: async (e) => { e.stopPropagation(); try { R.toast(await R.rpc('bots_enqueue', { bot: b.id, enabled: b.enabled }) || 'job enfileirado', 'ok'); refresh(); } catch (er) { R.toast(er.message, 'err'); } } }, icon('play', 13), 'Rodar');
        const botCards = h('div', { class: 'grid g3' }, d.bots.map((b) => h('div', { class: 'card hover' + (sel === b.id ? ' current' : ''), style: { cursor: 'pointer', display: 'flex', flexDirection: 'column', gap: '10px' }, onclick: () => { sel = b.id; refresh(); } },
          h('div', { style: { display: 'flex', alignItems: 'center', gap: '10px' } }, h('b', { style: { flex: 1 } }, b.name), toggle(b)),
          h('div', { style: { color: 'var(--dim)', fontSize: '12.5px' } }, projName(b)),
          h('div', { style: { display: 'flex', gap: '8px', alignItems: 'center' } }, h('span', { class: 'chip' }, b.kind), b.pending ? h('span', { class: 'chip warn' }, b.pending + ' na fila') : null, h('div', { style: { flex: 1 } }), runBtn(b)))));
        const bots = mode === 'info' ? h('div', {}, h('h3', {}, 'Bots'), botCards) : h('div', { class: 'card' }, h('h3', {}, 'Bots'), h('table', { class: 't' },
          h('tr', {}, h('th', {}, 'Projeto'), h('th', {}, 'Bot'), h('th', {}, 'Tipo'), h('th', {}, 'Fila'), h('th', {}, 'Ligado'), h('th', {})),
          d.bots.map((b) => h('tr', { class: 'click' + (sel === b.id ? ' sel' : ''), onclick: () => { sel = b.id; refresh(); } },
            h('td', {}, (d.projects.find((p) => p.id === b.project_id) || {}).name || b.project_id), h('td', {}, b.name), h('td', {}, h('span', { class: 'chip' }, b.kind)),
            h('td', {}, b.pending ? h('span', { class: 'chip warn' }, b.pending) : '—'),
            h('td', {}, toggle(b)),
            h('td', {}, runBtn(b))))));
        const jobs = h('div', { class: 'card', style: { marginTop: '16px' } }, h('h3', {}, sel ? 'Jobs do bot selecionado' : 'Jobs recentes (selecione um bot para filtrar)'), d.jobs.length ? h('table', { class: 't' },
          h('tr', {}, h('th', {}, '#'), h('th', {}, 'Tipo'), h('th', {}, 'Status'), h('th', {}, 'Criado'), h('th', {}, 'Erro'), h('th', {})),
          d.jobs.map((j) => h('tr', { class: 'click', onclick: () => detail(j) }, h('td', { class: 'mono' }, j.id), h('td', {}, j.kind), h('td', {}, h('span', { class: 'chip ' + (JOB[j.status] || '') }, j.status)), h('td', {}, j.created_at || '—'), h('td', { style: { color: 'var(--x-red)', maxWidth: '300px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' } }, j.error || ''),
            h('td', {}, ['pending', 'queued', 'running'].includes(j.status) && h('button', { class: 'btn sm danger', onclick: async (e) => { e.stopPropagation(); try { await R.rpc('bots_cancel', { job: j.id }); R.toast('Cancelado', 'ok'); refresh(); } catch (er) { R.toast(er.message, 'err'); } } }, 'Cancelar'))))) : h('div', { style: { color: 'var(--dim)' } }, 'sem jobs'));
        body.replaceChildren(bots, jobs);
      }
      async function refresh() {
        try { draw(await R.rpc('bots', sel ? { bot: sel } : {}, 30000)); }
        catch (e) { body.replaceChildren(h('div', { class: 'card' }, h('div', { class: 'err', style: { color: 'var(--x-red)' } }, e.message))); sub.textContent = ''; }
      }
      const stop = R.poll(refresh, 4);
      root.append(h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Bots'), sub), h('div', { class: 'grow' }), envBox, R.mode.seg((k) => { mode = k; if (lastData) draw(lastData); }).el), body);
      return { el: root, destroy: () => { stop(); back.remove(); drawer.remove(); } };
    },
  };
})();
