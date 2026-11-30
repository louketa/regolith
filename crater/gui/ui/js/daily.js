// DAILY: o que você fez no último dia útil (commits, PRs, work items) virado em daily pelo `claude -p`
(() => {
  const { h, icon } = R;
  R.views.daily = {
    label: 'Daily',
    icon: 'note',
    render() {
      const text = h('div', { class: 'daily-text' });
      const meta = h('p', {}, ' ');
      const warn = h('div');
      const gen = h('button', { class: 'btn primary', onclick: generate }, icon('bolt', 16), 'Gerar daily');
      const copy = h('button', { class: 'btn', onclick: async () => { try { await navigator.clipboard.writeText(text.textContent); R.toast('Daily copiada', 'ok'); } catch (e) { R.toast('Não consegui copiar', 'err'); } } }, icon('logs', 16), 'Copiar');
      let current = '';
      function show(t) {
        current = t || '';
        text.replaceChildren(current ? document.createTextNode(current) : h('div', { class: 'empty' }, icon('note', 44), h('h2', {}, 'Ainda sem daily de hoje'), h('div', {}, 'Clique em "Gerar daily": o Claude lê seus commits, PRs e work items.')));
        copy.disabled = !current;
      }
      async function generate() {
        gen.disabled = true;
        gen.replaceChildren(h('span', { class: 'spin' }), 'Gerando com o Claude… (até 3 min)');
        try {
          const r = await R.rpc('daily_generate', {}, 200000);
          if (r.empty) R.toast('Nada para resumir: sem commits ou work items no período', 'err');
          else { show(r.text); R.toast(`Daily pronta · ${r.commits} commits, ${r.prs} PRs`, 'ok'); if (r.save_error) R.toast('Não salvou: ' + r.save_error, 'err'); }
          warn.replaceChildren(...(r.warnings || []).map((w) => h('div', { class: 'chip warn', style: { marginRight: '6px' } }, w)));
        } catch (e) { R.toast(e.message, 'err'); }
        gen.disabled = false;
        gen.replaceChildren(icon('bolt', 16), 'Gerar daily');
      }
      R.rpc('daily_status').then((d) => {
        meta.textContent = `${d.date} · desde ${d.since}${d.config_error ? ' · ' + d.config_error : ''}`;
        show(d.text);
      }).catch((e) => R.toast(e.message, 'err'));
      const el = h('div', { class: 'screen' }, h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Daily'), meta), h('div', { class: 'grow' }), copy, gen), warn, h('div', { class: 'card rise', style: { animationDelay: '100ms', minHeight: '240px' } }, text));
      return { el };
    },
  };
})();
