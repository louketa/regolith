// INÍCIO: marca, saudação, medidores ao vivo e atalhos
(() => {
  const { h, icon } = R;

  const greeting = () => {
    const hr = new Date().getHours();
    return hr < 5 ? 'Madrugada produtiva' : hr < 12 ? 'Bom dia' : hr < 18 ? 'Boa tarde' : 'Boa noite';
  };
  const when = () => new Date().toLocaleDateString('pt-BR', { weekday: 'long', day: 'numeric', month: 'long' });

  R.views.home = {
    label: 'Início',
    icon: 'home',
    render() {
      const offs = [];
      const hero = h('div', { class: 'hero rise' },
        h('div', { html: R.moonSvg(132) }),
        h('div', {},
          h('div', { class: 'eyebrow' }, 'painel de controle'),
          h('h1', {}, 'regolith'),
          h('div', { class: 'greet' }, R.settings.nome ? `${greeting()}, ${R.settings.nome}.` : `${greeting()}.`),
          h('div', { class: 'when' }, when())));

      // medidores
      const ram = R.ring({ size: 84, stroke: 8, color: 'var(--accent2)', unit: '%' });
      const cpu = R.ring({ size: 84, stroke: 8, color: 'var(--yellow)', unit: '%' });
      const gpu = R.ring({ size: 84, stroke: 8, color: 'var(--accent1)', unit: '%' });
      const sys = R.ring({ size: 84, stroke: 8, color: 'var(--green)' });
      const mk = (ring, k) => {
        const v = h('div', { class: 'v' }, '–');
        const s = h('div', { class: 's' }, ' ');
        return { v, s, el: h('div', { class: 'card stat' }, ring.el, h('div', { class: 'meta' }, h('div', { class: 'k' }, k), v, s)) };
      };
      const cRam = mk(ram, 'Memória WSL');
      const cCpu = mk(cpu, 'Carga do CPU');
      const cGpu = mk(gpu, 'GPU');
      const cSys = mk(sys, 'Sistemas');
      const stats = h('div', { class: 'grid g4' }, cRam.el, cCpu.el, cGpu.el, cSys.el);
      R.stagger(stats, 60);

      // atalhos
      const goto = (v) => () => R.go(v);
      const lSys = h('p', {}, 'Suba e derrube seus projetos locais.');
      const lGpu = h('p', {}, 'Modos, teto de clock e proteção.');
      const lThm = h('p', {}, 'Carregando…');
      const launch = (view, ico, title, p) =>
        R.tilt(h('button', { class: 'card launch', onclick: goto(view) }, h('div', { class: 'l-ico' }, icon(ico, 24)), h('div', {}, h('h2', {}, title), p), h('div', { class: 'go' }, 'abrir', icon('arrow', 15))));
      const launches = h('div', { class: 'grid g3', style: { marginTop: '16px' } },
        launch('systems', 'server', 'Sistemas', lSys),
        launch('gpu', 'gpu', 'GPU', lGpu),
        launch('themes', 'palette', 'Temas', lThm));
      R.stagger(launches, 70);
      launches.querySelectorAll('.rise').forEach((c) => (c.style.animationDelay = 300 + parseFloat(c.style.animationDelay) + 'ms'));

      const setThemeLine = () => (lThm.textContent = `${R.currentTheme()?.label || '…'} · ${R.themes.length} paletas`);
      if (R.themes.length) setThemeLine();
      offs.push(R.on('theme', setThemeLine));

      offs.push(R.feed('sysinfo', (d) => {
        const used = d.mem_total_mb - d.mem_available_mb;
        ram.set(used / d.mem_total_mb, Math.round((used / d.mem_total_mb) * 100));
        cRam.v.textContent = `${(used / 1024).toFixed(1)} GB`;
        cRam.s.textContent = `de ${(d.mem_total_mb / 1024).toFixed(1)} GB · ligado há ${R.fmtUptime(d.uptime_s)}`;
        const l = d.load[0] || 0;
        const f = l / (d.cores || 1);
        cpu.set(f, Math.round(f * 100));
        cCpu.v.textContent = l.toFixed(2);
        cCpu.s.textContent = `${d.cores} núcleos · 5 min: ${(d.load[1] || 0).toFixed(2)}`;
      }));
      offs.push(R.feed('gpu', (g) => {
        const s = g.sample;
        if (!s) {
          gpu.set(0, '–');
          cGpu.v.textContent = g.wsl ? 'sem leitura' : 'indisponível';
          cGpu.s.textContent = 'nvidia-smi não respondeu';
          return;
        }
        gpu.set(s.util / 100, s.util);
        cGpu.v.textContent = `${Math.round(s.watts)} W`;
        cGpu.s.textContent = `${s.pstate} · ${s.temp}°C · mem ${s.mem} MHz`;
        const d = g.daemon;
        lGpu.textContent = d ? `${d.mem_target >= 5000 ? 'Desempenho' : 'Economia'} · teto ${d.gpu_max ?? '—'} MHz` : 'Daemon offline';
      }));
      offs.push(R.feed('systems', (list) => {
        const run = list.filter((x) => x.state === 'running').length;
        sys.set(list.length ? run / list.length : 0, `${run}/${list.length}`);
        cSys.v.textContent = run ? `${run} no ar` : 'tudo parado';
        cSys.s.textContent = list.filter((x) => x.state === 'running').map((x) => x.id).slice(0, 3).join(', ') || 'nenhum rodando';
        lSys.textContent = `${run} rodando de ${list.length} cadastrados.`;
      }));

      const el = h('div', {}, hero, stats, launches);
      return { el, destroy: () => offs.forEach((f) => f()) };
    },
  };
})();
