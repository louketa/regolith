// AJUDA: o pop-up de atalhos (`?` em qualquer tela). A antiga tela Início virou a Hoje (wtf.js).
(() => {
  const { h, icon } = R;
  let popup = null;
  const keys = (key, what) => h('span', {}, h('kbd', {}, key), ' ' + what);

  function close() {
    if (popup) popup.remove();
    popup = null;
  }
  function open() {
    if (popup) return close();
    const rows = R.tabList().map(({ view, label, icon: ico, key }) =>
      h('button', { class: 'help-row', onclick: () => { close(); R.go(view); } }, icon(ico, 16), h('span', {}, label), key && h('kbd', {}, key)));
    popup = h('div', { class: 'help-wrap', onmousedown: (e) => e.target === popup && close() },
      h('div', { class: 'help-card' },
        h('h3', {}, 'Ajuda'),
        h('div', { class: 'help-list' }, rows),
        h('div', { class: 'help-foot' }, keys('Ctrl K', 'buscar ou executar'), keys('Ctrl + / -', 'zoom'), keys('?', 'ajuda'), keys('Esc', 'fechar'))));
    document.body.append(popup);
  }
  R.help = { toggle: open, close, isOpen: () => !!popup };
})();
