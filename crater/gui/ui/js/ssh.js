// SSH: as conexões de `~/.config/regolith/ssh.toml`; "Conectar" abre o `ssh` num terminal (a GUI nunca monta o comando)
(() => {
  const { h, icon } = R;
  R.views.ssh = {
    label: 'SSH',
    icon: 'terminal',
    render() {
      const holder = h('div');
      const sub = h('p', {}, ' ');
      let mode = R.mode.get();
      let data = null;
      const connect = async (e) => { try { await R.rpc('ssh_connect', { id: e.id }); R.toast(`Abrindo ${e.name}…`); } catch (er) { R.toast(er.message, 'err'); } };
      function draw() {
        const d = data;
        if (!d) return;
        if (!d.entries.length) { holder.replaceChildren(h('div', { class: 'empty' }, icon('terminal', 44), h('h2', {}, 'Nenhuma conexão'), h('div', {}, d.error || 'Cadastre em ~/.config/regolith/ssh.toml'))); return; }
        if (mode === 'list') {
          holder.replaceChildren(h('div', { class: 'llist' }, d.entries.map((e) => h('div', { class: 'lrow' },
            h('b', { class: 'l-main' }, e.name), h('span', { class: 'l-sub' }, e.description), h('code', { class: 'l-code mono' }, e.command),
            h('button', { class: 'icon-btn ok', title: 'Conectar', onclick: () => connect(e) }, icon('play', 16))))));
          return;
        }
        const grid = h('div', { class: 'grid g3' });
        grid.replaceChildren(...d.entries.map((e) => h('div', { class: 'card conn-card' },
          h('div', { style: { display: 'flex', gap: '12px', alignItems: 'center' } }, h('div', { class: 'r-ico', style: { width: '40px', height: '40px', borderRadius: '12px', display: 'grid', placeItems: 'center', background: 'color-mix(in srgb, var(--accent2) 14%, transparent)', color: 'var(--x-accent2)' } }, icon('terminal', 20)), h('div', {}, h('b', {}, e.name), h('div', { style: { color: 'var(--dim)', fontSize: '12.5px' } }, e.description))),
          h('code', {}, e.command),
          h('div', { style: { marginTop: 'auto' } }, h('button', { class: 'btn sm primary', onclick: () => connect(e) }, icon('play', 14), 'Conectar')))));
        R.stagger(grid, 50);
        holder.replaceChildren(grid);
      }
      R.rpc('ssh_list').then((d) => { data = d; sub.textContent = d.error ? d.error : `${d.entries.length} conexões`; draw(); }).catch((e) => R.toast(e.message, 'err'));
      const seg = R.mode.seg((k) => { mode = k; draw(); });
      return { el: h('div', { class: 'screen' }, h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'SSH'), sub), h('div', { class: 'grow' }), seg.el), holder) };
    },
  };
})();
