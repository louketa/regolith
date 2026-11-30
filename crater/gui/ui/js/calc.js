// CALC: o mesmo avaliador do TUI (regolith-core::calc_src) — `x = 5`, `^`, `%` é resto, 0xff, 1_000, ângulos em graus
(() => {
  const { h, icon } = R;
  const KEYS = [
    ['sin(', 'sin'], ['cos(', 'cos'], ['tan(', 'tan'], ['sqrt(', '√'], ['(', '('],
    ['7'], ['8'], ['9'], ['/', '÷', 'op'], [')', ')'],
    ['4'], ['5'], ['6'], ['*', '×', 'op'], ['^', 'xʸ', 'op'],
    ['1'], ['2'], ['3'], ['-', '−', 'op'], ['%', '%', 'op'],
    ['0'], ['.'], ['ans', 'ans'], ['+', '+', 'op'], ['=', '=', 'eq'],
  ];

  R.views.calc = {
    label: 'Calc',
    icon: 'calc',
    render() {
      const input = h('input', { placeholder: '2^10 + sqrt(144)', spellcheck: 'false', autofocus: true });
      const result = h('div', { class: 'calc-result' }, ' ');
      const radix = h('div', { class: 'radix' });
      const hist = h('div', { class: 'hist' });
      const vars = h('div', { class: 'kv' });
      const history = [];

      async function run() {
        const line = input.value.trim();
        if (!line) return;
        const r = await R.rpc('calc', { line });
        if (r.error) {
          result.className = 'calc-result err';
          result.textContent = r.error;
          return;
        }
        result.className = 'calc-result';
        result.textContent = r.text;
        radix.replaceChildren(...(r.radix || []).map((x) => h('span', {}, x)));
        history.unshift([line, r.text]);
        drawHist();
        vars.replaceChildren(...r.vars.flatMap((v) => [h('span', {}, v.name), h('span', { class: 'mono' }, v.value)]));
        input.value = '';
      }
      function drawHist() {
        hist.replaceChildren(...history.slice(0, 80).map(([l, r]) => h('div', { class: 'h-row', onclick: () => { input.value = l; input.focus(); } }, h('span', {}, l), h('b', {}, '= ' + r))));
        if (!history.length) hist.replaceChildren(h('div', { style: { color: 'var(--dim)', padding: '10px' } }, 'as contas aparecem aqui'));
      }
      drawHist();
      input.addEventListener('keydown', (e) => { if (e.key === 'Enter') run(); else if (e.key === 'Escape') { input.value = ''; } });

      const keys = h('div', { class: 'keys' }, KEYS.map(([val, label, cls]) => h('button', { class: 'key ' + (cls || ''), onclick: () => { if (val === '=') run(); else { input.value += val; input.focus(); } } }, label || val)),
        h('button', { class: 'key', style: { gridColumn: 'span 2' }, onclick: () => { input.value = ''; result.textContent = ' '; radix.replaceChildren(); input.focus(); } }, 'C'),
        h('button', { class: 'key', style: { gridColumn: 'span 2' }, onclick: () => { input.value = input.value.slice(0, -1); input.focus(); } }, '⌫'),
        h('button', { class: 'key', onclick: () => R.rpc('calc_reset').then(() => { vars.replaceChildren(); R.toast('variáveis limpas'); }) }, 'CE'));

      const left = h('div', {}, h('div', { class: 'card calc-screen' }, input, result, radix), keys);
      const right = h('div', { style: { display: 'flex', flexDirection: 'column', gap: '16px' } },
        h('div', { class: 'card' }, h('h3', {}, 'Histórico'), hist),
        h('div', { class: 'card' }, h('h3', {}, 'Variáveis'), vars));
      const el = h('div', { class: 'screen' }, h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Calc'), h('p', {}, 'digite e aperte Enter · x = 5 guarda variável · ans é o último resultado'))), R.stagger(h('div', { class: 'calc' }, left, right), 90));
      setTimeout(() => input.focus(), 400);
      return { el };
    },
  };
})();
