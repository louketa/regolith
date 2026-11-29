// GPU: quatro seções empilhadas no TUI (MODO GPU, P-STATES, QWEN, RENDERS); aqui viram abas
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
      const holder = h('div');
      let active = null;
      function mount(k) {
        key = k;
        try { localStorage.setItem('regolith.gpu.section', k); } catch (e) {}
        if (active && active.destroy) active.destroy();
        active = R.sections[k].render();
        holder.replaceChildren(active.el);
        holder.classList.remove('entering'); void holder.offsetWidth; holder.classList.add('entering');
      }
      const tabs = [['gpu', 'Modo GPU'], ['pstates', 'P-states'], ['qwen', 'Qwen'], ['renders', 'Renders']].filter(([k]) => allowed(k));
      const seg = R.seg(tabs, key, mount);
      const el = h('div', {}, h('div', { class: 'sections-head' }, seg.el), holder);
      mount(key);
      return { el, destroy: () => active && active.destroy && active.destroy() };
    },
  };
})();
