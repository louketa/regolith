// QWEN: o llama-server local (Windows): subir/parar, perfil, contexto, RAM e o log
(() => {
  const { h, icon } = R;
  R.sections.qwen = {
    render() {
      const phase = h('span', { class: 'chip' }, '…');
      const meta = h('div', { class: 'kv' });
      const btn = h('button', { class: 'btn primary' }, 'Ligar');
      const log = h('div', { class: 'logbox' });
      const agent = h('div', { style: { color: 'var(--dim)' } }, 'nenhum agente observado');
      const gauges = h('div', { class: 'gauges' });
      let last = null;
      const rUse = R.ring({ size: 96, stroke: 8, color: 'var(--accent2)', label: 'GPU', unit: '%' });
      const rVram = R.ring({ size: 96, stroke: 8, color: 'var(--accent1)', label: 'VRAM', unit: '%' });
      gauges.append(rUse.el, rVram.el);

      btn.addEventListener('click', async () => {
        if (!last) return;
        btn.disabled = true;
        try {
          if (last.phase === 'down') { await R.rpc('qwen_start', { profile: last.saved_profile || last.profiles[0].id }); R.toast('Subindo o servidor…'); }
          else { await R.rpc('qwen_stop'); R.toast('Parando o servidor…'); }
        } catch (e) { R.toast(e.message, 'err'); }
        setTimeout(() => (btn.disabled = false), 2500);
      });

      function update(d) {
        last = d;
        const P = { down: ['', 'parado'], loading: ['warn', 'carregando…'], up: ['ok', 'no ar'] }[d.phase];
        phase.className = 'chip ' + P[0];
        phase.textContent = d.wsl ? P[1] : 'fora do WSL';
        btn.textContent = d.phase === 'down' ? 'Ligar servidor' : 'Desligar';
        btn.className = 'btn ' + (d.phase === 'down' ? 'primary' : 'danger');
        const p = d.profiles.find((x) => x.id === (d.profile || d.saved_profile)) || d.profiles[0];
        meta.replaceChildren(...[['perfil', p ? `${p.name} · ${p.desc}` : '—'], ['contexto', d.ctx ? d.ctx.toLocaleString('pt-BR') + ' tokens' : '—'], ['RAM do servidor', d.ram_gb ? d.ram_gb.toFixed(1) + ' GB' : '—'], ['observação', p ? p.note : '']].flatMap(([k, v]) => [h('span', {}, k), h('span', {}, v)]));
        if (d.gpu) { rUse.set(d.gpu.util / 100, d.gpu.util); const tot = d.gpu.vram_used + d.gpu.vram_free; rVram.set(d.gpu.vram_used / tot, Math.round((d.gpu.vram_used / tot) * 100)); }
        agent.replaceChildren(...(d.agent && d.agent.active ? [h('b', {}, d.agent.active), ...(d.agent.activity || []).slice(-6).map((l) => h('div', { class: 'mono', style: { fontSize: '12px', color: 'var(--subtle)' } }, l))] : [document.createTextNode('nenhum agente observado')]));
        const stick = log.scrollTop + log.clientHeight >= log.scrollHeight - 24;
        log.replaceChildren(...d.log.map((l) => h('div', {}, l)));
        if (stick) log.scrollTop = log.scrollHeight;
      }
      const stop = R.poll(async () => update(await R.rpc('qwen')), 2);
      const el = h('div', { class: 'screen' }, R.head('Qwen', 'llama-server local (Windows)', R.gpuTabs).el,
        R.stagger(h('div', { class: 'gpu-grid' },
          h('div', { class: 'card' }, h('div', { style: { display: 'flex', alignItems: 'center', gap: '12px', marginBottom: '14px' } }, h('h3', { style: { margin: 0, flex: 1 } }, 'llama-server'), phase, btn), meta, h('div', { style: { marginTop: '18px' } }, gauges)),
          h('div', { class: 'card' }, h('h3', {}, 'Agente observado'), agent)), 90),
        h('div', { class: 'card rise', style: { animationDelay: '60ms' } }, h('h3', {}, 'log'), log));
      return { el, destroy: stop };
    },
  };
})();
