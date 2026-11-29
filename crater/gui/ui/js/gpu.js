// GPU: leitura ao vivo + os mesmos pedidos que o TUI manda ao daemon elevado (modo, automático, retomada, teto, modo jogo)
(() => {
  const { h, icon } = R;
  const STATUS = { online: ['ok', 'daemon online'], observe: ['warn', 'só observando'], offline: ['bad', 'daemon offline'] };

  R.sections.gpu = {
    render() {
      const pending = new Set();
      let dragging = false;
      let last = null;

      // medidores
      const rUtil = R.ring({ size: 112, stroke: 9, color: 'var(--accent2)', label: 'uso', unit: '%' });
      const rTemp = R.ring({ size: 112, stroke: 9, color: 'var(--yellow)', label: 'temp', unit: '°' });
      const rPow = R.ring({ size: 112, stroke: 9, color: 'var(--accent1)', label: 'watts', unit: 'W' });
      const spark = R.spark({ w: 400, h: 76, color: 'var(--accent2)' });

      const pstate = h('span', { class: 'chip acc' }, 'P–');
      const coreV = h('b', { class: 'mono' }, '–');
      const memV = h('b', { class: 'mono' }, '–');
      const vramTxt = h('span', { class: 'mono', style: { color: 'var(--subtle)' } }, '–');
      const vramBar = h('i', { style: { width: '0%' } });

      const live = h('div', { class: 'card live' },
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '12px', marginBottom: '6px' } }, h('h3', { style: { margin: 0, flex: 1 } }, 'Ao vivo'), pstate),
        h('div', { class: 'gauges' }, rUtil.el, rTemp.el, rPow.el),
        h('div', { style: { display: 'flex', gap: '28px', margin: '18px 4px 12px' } },
          h('div', {}, h('div', { class: 'eyebrow' }, 'núcleo'), h('div', {}, coreV, ' MHz')),
          h('div', {}, h('div', { class: 'eyebrow' }, 'memória'), h('div', {}, memV, ' MHz'))),
        h('div', { style: { display: 'flex', justifyContent: 'space-between', margin: '0 4px 6px' } }, h('span', { class: 'eyebrow' }, 'VRAM'), vramTxt),
        h('div', { class: 'bar' }, vramBar),
        h('div', { class: 'eyebrow', style: { margin: '18px 4px 4px' } }, 'consumo · últimos 90 s'),
        h('div', { class: 'spark-wrap' }, spark.el));

      // modos
      const mEco = h('button', { class: 'mode', onclick: () => request('gpu_mode', { mem: 810 }, 'Modo economia') },
        h('div', { class: 'm-name' }, icon('moon', 18), 'Economia'), h('div', { class: 'm-sub' }, 'memória 810 MHz fixa'), h('div', { class: 'm-w' }, '~28 W'));
      const mPerf = h('button', { class: 'mode', onclick: () => request('gpu_mode', { mem: 9501 }, 'Modo desempenho') },
        h('div', { class: 'm-name' }, icon('bolt', 18), 'Desempenho'), h('div', { class: 'm-sub' }, 'memória 9501 MHz fixa'), h('div', { class: 'm-w' }, '~85 W'));

      // proteção
      const sw = (fn) => h('button', { class: 'switch', onclick: fn });
      const swAuto = sw(() => request('gpu_auto', { on: !last.daemon.auto }, 'Automático', swAuto));
      const swResume = sw(() => request('gpu_resume', {}, 'Retomada', swResume));
      const swDeep = sw(() => deep());
      const rowOf = (ico, title, sub, control) => h('div', { class: 'row' }, h('div', { class: 'r-ico' }, icon(ico, 18)), h('div', { class: 'r-main' }, h('b', {}, title), h('span', {}, sub)), control);

      // teto de clock
      const cap = h('input', { type: 'range', min: 1500, max: 2100, step: 30, value: 1800 });
      const capV = h('b', { class: 'mono', style: { fontSize: '22px' } }, '1800');
      const capBtn = h('button', { class: 'btn sm primary', onclick: () => request('gpu_max', { mhz: +cap.value }, `Teto ${cap.value} MHz`) }, icon('check', 14), 'Aplicar');
      cap.addEventListener('pointerdown', () => (dragging = true));
      addEventListener('pointerup', () => (dragging = false));
      cap.addEventListener('input', () => (capV.textContent = cap.value));
      const preset = (mhz, txt) => h('button', { class: 'btn sm', onclick: () => { cap.value = mhz; capV.textContent = mhz; } }, txt);

      const health = h('div', { class: 'r-main' });
      const alertBox = h('div');
      const logBox = h('div', { class: 'logbox' });

      const side = h('div', { style: { display: 'flex', flexDirection: 'column', gap: '16px' } },
        h('div', { class: 'card' }, h('h3', {}, 'Modo'), h('div', { class: 'modes' }, mEco, mPerf)),
        h('div', { class: 'card' }, h('h3', {}, 'Proteção'),
          rowOf('bolt', 'Automático', 'sobe a memória com carga >40%, desce após 5 min', swAuto),
          rowOf('refresh', 'Retomada', 'reaplica o modo ao acordar do sleep', swResume),
          rowOf('game', 'Modo Jogo', 'ao abrir um jogo: fecha navegador, apps e WSL', swDeep)),
        h('div', { class: 'card' },
          h('div', { style: { display: 'flex', alignItems: 'baseline', gap: '8px', marginBottom: '14px' } }, h('h3', { style: { margin: 0, flex: 1 } }, 'Teto de clock'), capV, h('span', { style: { color: 'var(--dim)' } }, 'MHz')),
          cap,
          h('div', { style: { display: 'flex', gap: '8px', marginTop: '14px' } }, preset(1800, 'Undervolt 1800'), preset(2100, 'Fábrica 2100'), h('div', { style: { flex: 1 } }), capBtn)),
        h('div', { class: 'card' }, h('h3', {}, 'Saúde (TDR)'), h('div', { class: 'row' }, h('div', { class: 'r-ico' }, icon('shield', 18)), health), alertBox));

      const statusChip = h('span', { class: 'chip' }, '…');
      const head = h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'GPU'), h('p', {}, 'RTX · leitura ao vivo e controle pelo daemon')), h('div', { class: 'grow' }), statusChip);
      const grid = R.stagger(h('div', { class: 'gpu-grid' }, live, side), 90);
      const logCard = h('div', { class: 'card rise', style: { marginTop: '16px', animationDelay: '300ms' } }, h('h3', {}, 'nvlock.log'), logBox);
      const root = h('div', {}, head, grid, logCard);

      async function request(cmd, args, label, sw) {
        if (!last || last.status !== 'online') return R.toast('O daemon está offline: nada foi enviado', 'err');
        sw && sw.classList.add('busy');
        try {
          const id = await R.rpc(cmd, args);
          pending.add(id);
          R.toast(`${label}: pedido enviado`);
        } catch (e) {
          R.toast(e.message, 'err');
          sw && sw.classList.remove('busy');
        }
      }
      async function deep() {
        swDeep.classList.add('busy');
        try {
          await R.rpc('gpu_deep', { on: !last.deep });
          R.toast(!last.deep ? 'Modo Jogo ligado' : 'Modo Jogo desligado', 'ok');
        } catch (e) {
          R.toast(e.message, 'err');
        }
        const g = await R.rpc('gpu').catch(() => null);
        if (g) update(g);
      }

      function update(g) {
        last = g;
        const [cls, txt] = STATUS[g.status] || STATUS.offline;
        statusChip.className = 'chip ' + cls;
        statusChip.textContent = g.wsl ? txt : 'fora do WSL';
        const s = g.sample;
        if (s) {
          rUtil.set(s.util / 100, s.util);
          rTemp.set(s.temp / 90, s.temp);
          rTemp.color(s.temp > 80 ? 'var(--red)' : s.temp > 68 ? 'var(--yellow)' : 'var(--green)');
          rPow.set(s.watts / 200, Math.round(s.watts));
          pstate.textContent = s.pstate;
          R.tween(coreV, s.core);
          R.tween(memV, s.mem);
          const tot = s.vram_used + s.vram_free;
          vramBar.style.width = (s.vram_used / tot) * 100 + '%';
          vramTxt.textContent = `${(s.vram_used / 1024).toFixed(1)} / ${(tot / 1024).toFixed(1)} GB`;
          spark.set(R.hist.watts, 200);
        }
        const d = g.daemon;
        const ok = g.status === 'online';
        mEco.classList.toggle('active', !!d && d.mem_target < 5000);
        mPerf.classList.toggle('active', !!d && d.mem_target >= 5000);
        [mEco, mPerf].forEach((b) => (b.disabled = !ok));
        for (const [b, v] of [[swAuto, d && d.auto], [swResume, d && d.resume], [swDeep, g.deep]]) {
          b.classList.toggle('on', !!v);
          b.classList.remove('busy');
        }
        if (d) {
          if (d.gpu_max != null && !dragging) {
            cap.value = d.gpu_max;
            capV.textContent = d.gpu_max;
          }
          capBtn.disabled = !ok || d.gpu_max == null;
          const hl = d.health;
          health.replaceChildren(h('b', {}, hl ? (hl.seven_days ? `${hl.seven_days} TDR em 7 dias` : 'nenhum TDR em 7 dias') : 'sem dados'), h('span', {}, hl ? `sem TDR há ${hl.since || '—'}${hl.last ? ' · último ' + hl.last : ''}` : ''));
          alertBox.replaceChildren(...(d.tdr_alert ? [h('div', { class: 'chip bad', style: { marginTop: '8px' } }, icon('alert', 14), d.tdr_alert)] : []));
          const r = d.last_result;
          if (r && pending.has(r.id)) {
            pending.delete(r.id);
            R.toast(r.msg || (r.ok ? 'feito' : 'recusado'), r.ok ? 'ok' : 'err');
          }
        }
        const stick = logBox.scrollTop + logBox.clientHeight >= logBox.scrollHeight - 24;
        logBox.replaceChildren(...g.log.map((l) => h('div', {}, l)));
        if (stick) logBox.scrollTop = logBox.scrollHeight;
      }

      const off = R.feed('gpu', update);
      return { el: root, destroy: off };
    },
  };
})();
