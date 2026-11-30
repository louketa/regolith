// GPU: leitura ao vivo + os mesmos pedidos que o TUI manda ao daemon elevado (modo, automático, retomada, teto, modo jogo)
(() => {
  const { h, icon } = R;
  const STATUS = { online: ['ok', 'daemon online'], observe: ['warn', 'só observando'], offline: ['bad', 'daemon offline'] };
  const NS = 'http://www.w3.org/2000/svg';

  const svg = (tag, attrs, text) => {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
    if (text != null) e.textContent = text;
    return e;
  };
  // indicador com valor grande, unidade e minigráfico dos últimos 90 s
  function tile(label, unit, tone, color, extra) {
    const value = h('b', { class: 'text-[26px] font-semibold ' + tone }, '–');
    const line = svg('path', { fill: 'none', stroke: color, 'stroke-width': 1.6, 'stroke-linejoin': 'round', 'vector-effect': 'non-scaling-stroke' });
    const chart = svg('svg', { viewBox: '0 0 160 28', preserveAspectRatio: 'none', class: 'mt-1 h-7 w-full', role: 'img', 'aria-label': label + ' nos últimos 90 segundos' });
    chart.append(line);
    const el = h('div', { class: 'card' }, h('div', { class: 'flex items-center justify-between' }, h('span', { class: 'lbl' }, label), extra),
      h('div', {}, value, h('span', { class: 'ml-0.5 text-sm text-dim' }, unit)), chart);
    return {
      el,
      set(v, series) {
        value.textContent = v;
        if (series.length < 2) return;
        const min = Math.min(...series), max = Math.max(...series, min + 1);
        line.setAttribute('d', series.map((p, i) => `${i ? 'L' : 'M'}${((i + 90 - series.length) * 160) / 89} ${26 - ((p - min) / (max - min)) * 24}`).join(' '));
      },
    };
  }

  // gráfico de potência: área + linha, eixos rotulados e o ponto "agora"
  function powerChart() {
    const root = svg('svg', { class: 'mt-2 block h-[230px] w-full', role: 'img', 'aria-label': 'Gráfico de potência em watts nos últimos 90 segundos' });
    const empty = h('div', { class: 'absolute inset-0 flex items-center justify-center text-dim' }, 'juntando amostras…');
    const el = h('div', { class: 'relative' }, root, empty);
    let values = [];
    function draw() {
      const w = root.clientWidth, hh = 230;
      if (!w) return;
      root.setAttribute('viewBox', `0 0 ${w} ${hh}`);
      const top = Math.max(100, Math.ceil(Math.max(0, ...values) / 25) * 25);
      const x0 = 44, x1 = w - 8, y0 = 14, y1 = 200;
      const X = (i) => x0 + ((i + 90 - values.length) * (x1 - x0)) / 89;
      const Y = (v) => y1 - (v / top) * (y1 - y0);
      const nodes = [];
      for (let i = 0; i <= 4; i++) {
        const v = (top / 4) * i;
        nodes.push(svg('path', { d: `M${x0} ${Y(v)}H${x1}`, style: 'stroke: var(--border)' }));
        nodes.push(svg('text', { x: 4, y: Y(v) + 4, 'font-size': 10.5, style: 'fill: var(--dim)' }, `${Math.round(v)}${i === 4 ? ' W' : ''}`));
      }
      [['−90 s', x0, 'start'], ['−60 s', x0 + (x1 - x0) / 3, 'middle'], ['−30 s', x0 + ((x1 - x0) * 2) / 3, 'middle'], ['agora', x1, 'end']]
        .forEach(([t, x, anchor]) => nodes.push(svg('text', { x, y: 220, 'font-size': 10.5, 'text-anchor': anchor, style: 'fill: var(--dim)' }, t)));
      if (values.length > 1) {
        const line = values.map((v, i) => `${i ? 'L' : 'M'}${X(i).toFixed(1)} ${Y(v).toFixed(1)}`).join(' ');
        nodes.push(svg('path', { d: `${line} L${x1} ${y1} L${X(0)} ${y1}Z`, style: 'fill: color-mix(in srgb, var(--accent1) 16%, transparent)' }));
        nodes.push(svg('path', { d: line, fill: 'none', 'stroke-width': 2, 'stroke-linejoin': 'round', style: 'stroke: var(--accent1)' }));
        nodes.push(svg('circle', { cx: x1, cy: Y(values[values.length - 1]), r: 4, style: 'fill: var(--accent1)' }));
      }
      root.replaceChildren(...nodes);
      empty.style.display = values.length > 1 ? 'none' : '';
    }
    const watch = new ResizeObserver(draw);
    watch.observe(root);
    return { el, set(v) { values = v; draw(); }, destroy: () => watch.disconnect() };
  }

  R.sections.gpu = {
    render() {
      const pending = new Set();
      let dragging = false;
      let last = null;

      const pstate = h('span', { class: 'chip !h-[18px]' }, 'P–');
      const tUse = tile('Uso', '%', 't-ok', 'var(--green)', pstate);
      const tTemp = tile('Temperatura', '°C', 't-warn', 'var(--yellow)');
      const tPow = tile('Potência', 'W', 't-hot', 'var(--accent1)');
      const coreV = h('b', { class: 'mono' }, '–');
      const memV = h('b', { class: 'mono' }, '–');
      const capNow = h('div', { class: 'mt-2.5 text-[11px] text-dim' }, '');
      const clockLine = (label, v, extra) => h('div', { class: 'mt-1.5 flex justify-between' }, h('span', { class: 'text-dim' }, label), h('span', {}, v, extra));
      const tClock = h('div', { class: 'card' }, h('div', { class: 'lbl' }, 'Clock'), clockLine('Núcleo', coreV, ' MHz'), clockLine('Memória', memV, ' MHz'), capNow);
      const vramTxt = h('span', { class: 'mono text-[11.5px]' }, '–');
      const vramPct = h('b', { class: 'text-[26px] font-semibold' }, '–');
      const vramBar = h('i', { style: { width: '0%' } });
      const tVram = h('div', { class: 'card' }, h('div', { class: 'flex justify-between' }, h('span', { class: 'lbl' }, 'VRAM'), vramTxt), h('div', {}, vramPct, h('span', { class: 'ml-0.5 text-sm text-dim' }, '%')), h('div', { class: 'bar mt-3 !h-2' }, vramBar));

      const chart = powerChart();
      const peak = h('span', { class: 'chip' }, 'pico –');
      const chartCard = h('section', { class: 'card flex-none' }, h('div', { class: 'flex items-center gap-1.5' }, h('span', { class: 'lbl grow' }, 'Consumo · últimos 90 s'), h('span', { class: 'chip warn' }, 'Watts'), peak), chart.el);
      R.fold(chartCard, 'gpu.consumo');
      const term = R.term('nvlock.log');
      R.fold(term.el, 'gpu.log');
      const logCard = h('section', { class: 'card flush min-h-[140px] flex-1 has-[.folded]:!min-h-0 has-[.folded]:!flex-none' }, term.el);

      // modos
      const mode = (ico, name, sub, mem) => {
        const tag = h('span', { class: 'chip ml-auto !h-[18px]' }, 'ativo');
        const b = h('button', { class: 'rounded-[10px] border border-line bg-inset px-3 py-2.5 text-left disabled:opacity-50', onclick: () => setMode(mem) },
          h('div', { class: 'flex items-center gap-2 font-semibold' }, icon(ico, 16), name, tag),
          h('div', { class: 'mt-1 text-[11.5px] text-dim' }, sub));
        b.set = (on) => {
          b.classList.toggle('!border-accent', on);
          b.classList.toggle('bg-accent/10', on);
          b.setAttribute('aria-pressed', on ? 'true' : 'false');
          tag.style.display = on ? '' : 'none';
        };
        b.set(false);
        return b;
      };
      const mEco = mode('moon', 'Economia', 'memória 810 MHz · ~28 W', 810);
      const mPerf = mode('bolt', 'Desempenho', 'memória 9501 MHz · ~85 W', 9501);
      const setMode = (mem) => request('gpu_mode', { mem }, mem < 5000 ? 'Modo economia' : 'Modo desempenho');

      // proteção
      const swAuto = R.toggle(false, 'Automático', () => last?.daemon && request('gpu_auto', { on: !last.daemon.auto }, 'Automático', swAuto));
      const swResume = R.toggle(false, 'Retomada', () => request('gpu_resume', {}, 'Retomada', swResume));
      const swDeep = R.toggle(false, 'Modo Jogo', () => deep());
      const guard = (title, sub, control) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'font-semibold' }, title), h('div', { class: 'text-[11.5px] text-dim' }, sub)), control);

      // teto de clock
      const cap = h('input', { type: 'range', min: 1500, max: 2100, step: 30, value: 1800, 'aria-label': 'Teto de clock em MHz' });
      const capV = h('b', { class: 'mono text-[22px]' }, '1800');
      const capBtn = R.btn('Aplicar', () => request('gpu_max', { mhz: +cap.value }, `Teto ${cap.value} MHz`), { tone: 'primary' });
      const stopDrag = () => (dragging = false);
      cap.addEventListener('pointerdown', () => (dragging = true));
      addEventListener('pointerup', stopDrag);
      cap.addEventListener('input', () => (capV.textContent = cap.value));
      const preset = (mhz, txt) => h('button', { class: 'chip !h-[26px] !px-2.5', onclick: () => { cap.value = mhz; capV.textContent = mhz; } }, txt);

      const health = h('div', { class: 'min-w-0' });
      const healthIco = h('span', { class: 'chip !h-[34px] !w-[34px] !px-0' }, icon('shield', 16));
      const alertBox = h('div');

      const side = h('aside', { class: 'col scroll w-[440px] max-w-[40%] flex-none' },
        R.fold(h('section', { class: 'card flex-none' }, h('div', {}, h('span', { class: 'lbl' }, 'Modo')), h('div', { class: 'mt-2.5 grid grid-cols-2 gap-2.5' }, mEco, mPerf)), 'gpu.modo'),
        R.fold(h('section', { class: 'card flex-none !pb-1' }, h('div', {}, h('span', { class: 'lbl' }, 'Proteção')),
          h('div', {},
            guard('Automático', 'sobe a memória com carga >40%, desce após 5 min', swAuto),
            guard('Retomada', 'reaplica o modo ao acordar do sleep', swResume),
            guard('Modo Jogo', 'ao abrir um jogo: fecha navegador, apps e WSL', swDeep))), 'gpu.protecao'),
        R.fold(h('section', { class: 'card flex-none' },
          h('div', { class: 'flex items-baseline gap-2' }, h('span', { class: 'lbl grow' }, 'Teto de clock'), capV, h('span', { class: 'text-dim' }, 'MHz')),
          h('div', { class: 'my-2.5' }, cap),
          h('div', { class: 'flex items-center gap-2' }, preset(1800, 'Undervolt 1800'), preset(2100, 'Fábrica 2100'), h('div', { class: 'grow' }), capBtn)), 'gpu.teto'),
        R.fold(h('section', { class: 'card flex-1' }, h('div', {}, h('span', { class: 'lbl' }, 'Saúde (TDR)')), h('div', { class: 'mt-2.5 flex items-center gap-3' }, healthIco, health), alertBox), 'gpu.saude'));

      const statusChip = h('span', { class: 'chip' }, '…');
      const head = R.head('GPU', 'RTX · leitura ao vivo e controle pelo daemon', R.gpuTabs, statusChip);
      const el = h('div', { class: 'screen fit' }, head.el,
        h('div', { class: 'tiles' }, tUse.el, tTemp.el, tPow.el, tClock, tVram),
        h('div', { class: 'md' }, h('div', { class: 'col md-main' }, chartCard, logCard), R.sideHandle(side, 'gpu.lado', 'controles', false, 'consumo'), side));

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
        if (!last) return;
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

      function drawSeries() {
        const s = last && last.sample;
        if (!s) return;
        tUse.set(s.util, R.hist.util);
        tTemp.set(s.temp, R.hist.temp);
        tPow.set(Math.round(s.watts), R.hist.watts);
        chart.set(R.hist.watts.slice());
        if (R.hist.watts.length) peak.textContent = `pico ${Math.round(Math.max(...R.hist.watts))} W`;
      }
      const tick = setInterval(() => !R.paused() && drawSeries(), 1000);

      function update(g) {
        last = g;
        const [cls, txt] = STATUS[g.status] || STATUS.offline;
        statusChip.className = 'chip ' + cls;
        statusChip.textContent = g.wsl ? txt : 'fora do WSL';
        const s = g.sample;
        if (s) {
          pstate.textContent = s.pstate;
          coreV.textContent = Math.round(s.core);
          memV.textContent = Math.round(s.mem);
          const tot = s.vram_used + s.vram_free;
          vramBar.style.width = (s.vram_used / tot) * 100 + '%';
          vramPct.textContent = Math.round((s.vram_used / tot) * 100);
          vramTxt.textContent = `${(s.vram_used / 1024).toFixed(1)} / ${(tot / 1024).toFixed(1)} GB`;
          drawSeries();
        }
        const d = g.daemon;
        const ok = g.status === 'online';
        mEco.set(!!d && d.mem_target < 5000);
        mPerf.set(!!d && d.mem_target >= 5000);
        [mEco, mPerf].forEach((b) => (b.disabled = !ok));
        for (const [b, v] of [[swAuto, d && d.auto], [swResume, d && d.resume], [swDeep, g.deep]]) {
          b.set(!!v);
          b.classList.remove('busy');
        }
        if (d) {
          if (d.gpu_max != null && !dragging) {
            cap.value = d.gpu_max;
            capV.textContent = d.gpu_max;
          }
          capNow.textContent = d.gpu_max != null ? `teto ${d.gpu_max} MHz` : '';
          capBtn.disabled = !ok || d.gpu_max == null;
          const hl = d.health;
          healthIco.className = 'chip !h-[34px] !w-[34px] !px-0 ' + (hl ? (hl.seven_days ? 'warn' : 'ok') : '');
          health.replaceChildren(h('div', { class: 'font-semibold' }, hl ? (hl.seven_days ? `${hl.seven_days} TDR em 7 dias` : 'nenhum TDR em 7 dias') : 'sem dados'), h('div', { class: 'text-[11.5px] text-dim' }, hl ? `sem TDR há ${hl.since || '—'}${hl.last ? ' · último ' + hl.last : ''}` : ''));
          alertBox.replaceChildren(...(d.tdr_alert ? [h('div', { class: 'chip bad mt-2 !h-auto !whitespace-normal py-1' }, icon('alert', 14), d.tdr_alert)] : []));
          const r = d.last_result;
          if (r && pending.has(r.id)) {
            pending.delete(r.id);
            R.toast(r.msg || (r.ok ? 'feito' : 'recusado'), r.ok ? 'ok' : 'err');
          }
        }
        term.set(g.log);
      }

      term.set([], 'lendo…');
      const off = R.feed('gpu', update);
      return {
        el,
        keys: [['1', 'economia'], ['2', 'desempenho'], ['p', 'painel']],
        onKey: (e) => {
          if (e.ctrlKey || (e.key !== '1' && e.key !== '2')) return false;
          setMode(e.key === '1' ? 810 : 9501);
          return true;
        },
        destroy: () => {
          off();
          clearInterval(tick);
          chart.destroy();
          removeEventListener('pointerup', stopDrag);
        },
      };
    },
  };
})();
