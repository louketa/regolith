// INÍCIO: só a marca, o atalho de ajuda (pop-up com todas as abas) e os atalhos embaixo
(() => {
  const { h, icon } = R;

  R.views.home = {
    label: 'Início',
    icon: 'home',
    render() {
      const keys = (key, what) => h('span', {}, h('kbd', {}, key), what);
      let popup = null;
      const close = () => {
        if (popup) popup.remove();
        popup = null;
      };
      const open = () => {
        if (popup) return close();
        const rows = R.tabList().map(({ view, label, icon: ico, key }) =>
          h('button', { class: 'help-row', onclick: () => { close(); R.go(view); } }, icon(ico, 18), h('span', {}, label), key && h('kbd', {}, key)));
        popup = h('div', { class: 'help-wrap', onmousedown: (e) => e.target === popup && close() },
          h('div', { class: 'help-card' },
            h('h2', {}, 'Ajuda'),
            h('div', { class: 'help-list' }, rows),
            h('div', { class: 'help-foot' }, keys('Ctrl K', 'buscar ou executar'), keys('Esc', 'fechar'))));
        document.body.append(popup);
      };
      const onKey = (e) => {
        if (e.ctrlKey || e.altKey || /INPUT|TEXTAREA/.test(document.activeElement.tagName)) return;
        if (e.key === '?') {
          e.preventDefault();
          open();
        } else if (e.key === 'Escape') close();
      };
      addEventListener('keydown', onKey);

      const el = h('div', { class: 'home-min' },
        h('div', { class: 'hero rise' }, h('h1', {}, 'regolith')),
        h('button', { class: 'help-btn', onclick: open }, 'Ajuda', h('kbd', {}, '?')),
        h('div', { class: 'home-keys' }, keys('?', 'ajuda'), keys('Ctrl K', 'buscar'), keys('Ctrl ,', 'configurações')));
      return {
        el,
        destroy: () => {
          close();
          removeEventListener('keydown', onKey);
        },
      };
    },
  };
})();
