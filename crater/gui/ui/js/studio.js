// CRIAR: o editor de configuração. O esquema (tipos e campos) vem do backend (`confedit`, o mesmo da aba CRIAR do TUI);
// a tela só desenha o formulário, então um tipo ou campo novo aparece aqui sem mudar nada.
(() => {
  const { h, icon } = R;
  const ITEM = 'flex flex-col items-start gap-0.5 rounded-xl border px-3 py-2.5 text-left ';
  const INPUT = 'w-full resize-y select-text rounded-[10px] border border-stroke bg-bg-deep px-[11px] py-[9px] text-inherit outline-none focus:border-accent2 ';

  R.views.studio = {
    label: 'Criar',
    icon: 'create',
    render() {
      let kinds = [];
      let kind = null;
      let items = [];
      let id = null; // null = nada aberto; '' = item novo
      let inputs = {};
      let dirty = false;
      let systems = [];

      const tabs = h('div');
      const list = h('div', { class: 'flex flex-col gap-1.5' });
      const form = h('div', { class: 'card flex flex-col gap-3.5 p-5' });
      const root = h('div', {},
        h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Criar'), h('p', {}, 'grupos, sistemas, abas e conexões, sem editar arquivo'))),
        tabs, h('div', { class: 'mt-4 grid grid-cols-[260px_minmax(0,1fr)] items-start gap-4' }, list, form));

      const fail = (e) => R.toast(e.message, 'err');
      // clicar duas vezes confirma
      const twice = (button, label, fn) => {
        let armed = 0;
        button.addEventListener('click', () => {
          if (armed) { clearTimeout(armed); armed = 0; button.textContent = label; fn(); return; }
          button.textContent = 'Clique de novo para confirmar';
          armed = setTimeout(() => { armed = 0; button.textContent = label; }, 3000);
        });
        return button;
      };
      const leave = () => !dirty || confirm('Há alterações sem salvar. Descartar?');

      async function load(keep) {
        items = await R.rpc('conf_list', { kind: kind.id });
        drawList();
        if (keep != null) await open(keep);
        else blank();
      }

      function blank() {
        id = null;
        dirty = false;
        form.replaceChildren(h('div', { class: 'empty' }, h('h2', {}, kind.label), h('div', {}, kind.help), h('div', {}, kind.create ? 'Escolha um item ao lado ou crie um novo.' : 'Escolha um arquivo ao lado.')));
      }

      function drawList() {
        const rows = items.map((it) => h('button', { class: ITEM + (it.id === id ? 'border-accent2 bg-accent2/14' : 'border-stroke'), onclick: () => { if (leave()) open(it.id).catch(fail); } }, h('b', {}, it.label), h('span', { class: 'max-w-full truncate text-xs text-dim' }, it.sub)));
        // sistemas chegam ordenados por grupo e modo: um título para cada
        const placed = [];
        let group = '';
        let mode = '';
        items.forEach((it, i) => {
          if (it.group && it.group !== group) {
            group = it.group;
            mode = '';
            placed.push(h('h3', { class: 'mt-3 border-b border-stroke pb-1 text-base font-bold text-accent2' }, group));
          }
          if (it.group && it.mode !== mode) {
            mode = it.mode;
            placed.push(h('div', { class: 'mt-1 text-[11px] font-bold uppercase tracking-widest text-dim' }, mode));
          }
          placed.push(rows[i]);
        });
        list.replaceChildren(
          ...(kind.create ? [h('button', { class: 'btn primary', onclick: () => { if (leave()) open('').catch(fail); } }, '+ Novo')] : []),
          ...placed);
      }

      function control(field, value) {
        const changed = () => { dirty = true; };
        if (field.kind === 'bool') {
          const b = h('button', { class: 'switch self-start' + (value ? ' on' : ''), onclick: () => { b.classList.toggle('on'); changed(); } });
          return { el: b, get: () => b.classList.contains('on') };
        }
        if (field.kind === 'choice') {
          const s = h('select', { class: INPUT + '[font:inherit]', onchange: changed }, [!field.required && h('option', { value: '' }, '(padrão)'), ...field.options.map((o) => h('option', { value: o }, o))]);
          s.value = value || (field.required ? field.options[0] : '');
          return { el: s, get: () => s.value };
        }
        const multi = ['long', 'list', 'numbers'].includes(field.kind);
        const text = Array.isArray(value) ? value.join('\n') : value == null ? '' : String(value);
        const rows = kind.id === 'arquivos' ? 24 : Math.min(8, Math.max(2, text.split('\n').length));
        const el = multi
          ? h('textarea', { class: INPUT + 'font-mono text-[12.5px]/[1.55]', rows, spellcheck: 'false', oninput: changed })
          : h('input', { class: INPUT + '[font:inherit]', type: 'text', spellcheck: 'false', oninput: changed });
        el.value = text;
        return { el, get: () => el.value };
      }

      // nos modos, os projetos cadastrados viram botões que põem e tiram a linha
      function picker(input) {
        const projects = [...new Set(systems.map((s) => s.project).filter(Boolean))].sort();
        const lines = () => input.value.split('\n').map((l) => l.trim()).filter(Boolean);
        const wrap = h('div', { class: 'flex flex-wrap gap-1.5' });
        const draw = () => wrap.replaceChildren(...[...projects, '*'].map((p) => h('button', {
          class: 'chip' + (lines().includes(p) ? ' acc' : ''),
          onclick: () => {
            const now = lines();
            input.value = (now.includes(p) ? now.filter((x) => x !== p) : [...now, p]).join('\n');
            input.dispatchEvent(new Event('input'));
          },
        }, p === '*' ? 'todo o resto' : p)));
        input.addEventListener('input', draw);
        draw();
        return wrap;
      }

      async function open(next) {
        const values = await R.rpc('conf_get', { kind: kind.id, id: next });
        if (kind.id === 'modos') systems = await R.rpc('systems').catch(() => []);
        id = next;
        dirty = false;
        inputs = {};
        const fields = kind.fields.map((f) => {
          const c = control(f, values[f.key]);
          inputs[f.key] = c;
          return h('label', { class: 'flex flex-col gap-[5px]' },
            h('b', {}, f.label + (f.required ? ' *' : '')),
            f.help && h('span', { class: 'text-xs text-dim' }, f.help),
            c.el,
            kind.id === 'modos' && f.key === 'sistemas' && picker(c.el));
        });
        const actions = h('div', { class: 'my-3 flex flex-wrap gap-2' },
          h('button', { class: 'btn primary', onclick: save }, 'Salvar'),
          kind.ordered && id !== '' && h('button', { class: 'btn', onclick: () => move(-1) }, '↑ subir'),
          kind.ordered && id !== '' && h('button', { class: 'btn', onclick: () => move(1) }, '↓ descer'),
          h('div', { class: 'flex-1' }),
          kind.create && id !== '' && twice(h('button', { class: 'btn danger' }, 'Apagar'), 'Apagar', remove));
        const title = id === '' ? 'Novo' : (items.find((i) => i.id === id) || {}).label || id;
        form.replaceChildren(h('h2', {}, title), ...fields, actions);
        drawList();
      }

      async function save() {
        const values = Object.fromEntries(Object.entries(inputs).map(([k, c]) => [k, c.get()]));
        try {
          const saved = await R.rpc('conf_save', { kind: kind.id, id, values });
          dirty = false;
          R.toast('Salvo', 'ok');
          after();
          await refreshKinds();
          await load(saved);
        } catch (e) { fail(e); }
      }
      async function remove() {
        try {
          await R.rpc('conf_delete', { kind: kind.id, id });
          R.toast('Apagado', 'ok');
          after();
          await load();
        } catch (e) { fail(e); }
      }
      async function move(delta) {
        try { await load(await R.rpc('conf_move', { kind: kind.id, id, delta })); } catch (e) { fail(e); }
      }
      // o resto da janela precisa saber: abas novas, configurações
      function after() {
        if (kind.id === 'abas') R.refreshCustom();
        if (kind.id === 'arquivos') R.rpc('settings').then((d) => R.applySettings(d.values)).catch(() => {});
      }

      // modos e grupos são opções de campos: relê o esquema depois de mudar algo
      async function refreshKinds() {
        kinds = await R.rpc('conf_kinds');
        kind = kinds.find((x) => x.id === kind.id);
      }

      function pick(k) {
        kind = kinds.find((x) => x.id === k);
        load().catch(fail);
      }

      R.rpc('conf_kinds').then((k) => {
        kinds = k;
        const seg = R.seg(k.map((x) => [x.id, x.label]), k[0].id, (next) => {
          if (leave()) pick(next);
          else seg.set(kind.id);
        });
        tabs.replaceChildren(seg.el);
        pick(k[0].id);
      }).catch(fail);

      return { el: root };
    },
  };
})();
