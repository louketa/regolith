// GPU: quatro seções empilhadas no TUI (MODO GPU, P-STATES, QWEN, RENDERS); aqui viram um segmentado no cabeçalho
(() => {
  const { h } = R;
  R.views.gpu = {
    label: 'GPU',
    icon: 'gpu',
    render() {
      let key = 'gpu';
      try { key = localStorage.getItem('regolith.gpu.section') || 'gpu'; } catch (e) {}
      if (R.initialSection && R.sections[R.initialSection]) key = R.initialSection;
      // P-states é recurso opcional (settings.toml `recursos`): desligado, a aba não existe
      const allowed = (k) => k !== 'pstates' || (R.settings.recursos || []).includes('pstates');
      if (!R.sections[key] || !allowed(key)) key = 'gpu';
      const el = h('div', { class: 'contents' });
      let active = null;
      const tabs = [['gpu', 'Modo GPU'], ['pstates', 'P-states'], ['qwen', 'Qwen'], ['renders', 'Renders']].filter(([k]) => allowed(k));
      function mount(k) {
        key = k;
        try { localStorage.setItem('regolith.gpu.section', k); } catch (e) {}
        if (active && active.destroy) active.destroy();
        // cada seção põe o segmentado no próprio cabeçalho
        R.gpuTabs = R.seg(tabs, key, mount).el;
        active = R.sections[k].render();
        el.replaceChildren(active.el);
        R.keys(active.keys || []);
      }
      mount(key);
      return {
        el,
        get keys() { return active.keys || []; },
        onKey: (e) => !!(active && active.onKey && active.onKey(e)),
        destroy: () => active && active.destroy && active.destroy(),
      };
    },
  };
})();
