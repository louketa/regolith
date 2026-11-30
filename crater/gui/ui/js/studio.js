// CRIAR: o editor de configuração. O esquema (tipos, campos e blocos) vem do backend (`confedit`, o mesmo da aba CRIAR
// do TUI); a tela só desenha, então um tipo ou campo novo aparece aqui sem mudar nada.
(() => {
  const { h, icon } = R;
  const WIDE = ['description', 'start', 'check', 'source', 'texto', 'actions'];
  const lines = (t) => String(t || '').split('\n').map((l) => l.trim()).filter(Boolean);

  R.views.studio = {
    label: 'Criar',
    icon: 'create',
    render() {
      let kinds = [];
      let kind = null;
      let items = [];
      let id = null; // null = nada aberto; '' = item novo
      let inputs = {};
      let clean = '';
      let query = '';
      let systems = [];

      const tabs = h('div');
      const head = R.head('Criar', 'grupos, sistemas, abas e conexões, sem editar arquivo', tabs);
      const newBtn = R.btn('Novo', () => create(), { icon: 'create', tone: 'primary' });
      const search = R.search('Filtrar', (v) => { query = v; drawTree(); }, '100%');
      const tree = h('nav', { class: 'scroll fill py-1.5', 'aria-label': 'Itens' });
      const treeCard = h('aside', { class: 'card flush w-[300px] max-w-[26%] flex-none' }, h('div', { class: 'flex flex-col gap-2 border-b border-line p-2.5 [&>.btn]:w-full' }, newBtn, search.el), tree);

      const form = h('div', { class: 'scroll fill flex min-w-0 flex-col gap-3', oninput: () => changed(), onchange: () => changed(), onkeydown: (e) => { if (e.key === 'Escape') { e.target.blur(); e.stopPropagation(); } } });
      const preview = h('aside', { class: 'col scroll w-[330px] flex-none max-[1180px]:hidden' });
      const bar = h('div', { class: 'card flex flex-none flex-wrap items-center gap-2.5 !py-2.5' });
      const dirtyNote = h('span', { class: 'flex items-center gap-1.5 text-[11.5px] text-warn' }, h('i', { class: 'dot warn !size-1.5' }), 'alterações não salvas');
      let discardBtn = null;
      let saveBtn = null;
      const right = h('section', { class: 'col flex-1' }, h('div', { class: 'md' }, form, R.sideHandle(preview, 'studio.previa', 'prévia', false, 'formulário'), preview), bar);
      const el = h('div', { class: 'screen fit' }, head.el, h('div', { class: 'md' }, treeCard, R.sideHandle(treeCard, 'studio.arvore', 'itens', true, 'editor'), right));

      const fail = (e) => R.toast(e.message, 'err');
      const values = () => Object.fromEntries(Object.entries(inputs).map(([k, c]) => [k, c.get()]));
      const dirty = () => id !== null && JSON.stringify(values()) !== clean;
      const leave = () => !dirty() || confirm('Há alterações sem salvar. Descartar?');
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

      async function load(keep) {
        items = await R.rpc('conf_list', { kind: kind.id });
        newBtn.style.display = kind.create ? '' : 'none';
        newBtn.lastChild.textContent = kind.id === 'sistemas' ? 'Novo sistema' : 'Novo';
        drawTree();
        if (keep != null) await open(keep);
        else if (!kind.create && items.length) await open(items[0].id);
        else blank();
      }

      function blank() {
        id = null;
        inputs = {};
        preview.replaceChildren();
        preview.style.display = 'none';
        bar.style.display = 'none';
        form.replaceChildren(h('div', { class: 'card fill' }, R.empty('create', kind.label, `${kind.help}. ${kind.create ? 'Escolha um item ao lado ou crie um novo.' : 'Escolha um item ao lado.'}`)));
        drawTree();
      }

      function drawTree() {
        const found = items.filter((it) => !query || `${it.label} ${it.sub} ${it.group} ${it.mode}`.toLowerCase().includes(query));
        const row = (it) => h('button', {
          class: 'mx-1.5 flex w-[calc(100%-12px)] items-center justify-between gap-2 rounded-[7px] px-2 py-1.5 text-left hover:bg-surface-2' + (it.id === id ? ' bg-accent/12 shadow-[inset_3px_0_0_var(--accent)]' : ''),
          'aria-current': it.id === id ? 'true' : null,
          title: it.sub,
          onclick: () => { if (leave()) open(it.id).catch(fail); },
        }, h('span', { class: 'cut' }, it.label), it.sub && it.sub !== it.label && h('span', { class: 'mono max-w-[45%] truncate text-[10.5px] text-dim' }, it.sub));
        // sistemas chegam ordenados por grupo e modo: um título para cada
        const nodes = [];
        let group = '';
        let mode = '';
        for (const it of found) {
          if (it.group && it.group !== group) {
            group = it.group;
            mode = '';
            nodes.push(h('div', { class: 'lbl px-3.5 pt-2.5 pb-1 !text-[var(--x-accent2)]' }, group));
          }
          if (it.group && it.mode !== mode) {
            mode = it.mode;
            nodes.push(h('div', { class: 'px-3.5 pt-1 pb-0.5 text-[11px] text-dim' }, mode));
          }
          nodes.push(row(it));
        }
        const keep = tree.scrollTop;
        tree.replaceChildren(...(nodes.length ? nodes : [h('div', { class: 'px-3.5 py-2 text-dim' }, query ? 'nada com esse filtro' : 'nada cadastrado')]));
        tree.scrollTop = keep;
      }

      function control(field, value) {
        if (field.kind === 'bool') {
          const b = R.toggle(!!value, field.label, () => { b.set(!b.classList.contains('on')); changed(); });
          return { el: b, get: () => b.classList.contains('on') };
        }
        if (field.kind === 'choice') {
          const s = h('select', { class: 'input' }, [!field.required && h('option', { value: '' }, '(padrão)'), ...field.options.map((o) => h('option', { value: o }, o))]);
          s.value = value || (field.required ? field.options[0] : '');
          return { el: s, get: () => s.value };
        }
        const multi = ['long', 'list', 'numbers'].includes(field.kind);
        const text = Array.isArray(value) ? value.join('\n') : value == null ? '' : String(value);
        const mono = multi || ['id', 'url', 'cwd', 'db'].includes(field.key);
        const input = multi
          ? h('textarea', { class: 'input font-mono !text-[12px]', rows: kind.id === 'arquivos' ? 24 : Math.min(8, Math.max(2, text.split('\n').length)), spellcheck: 'false' })
          : h('input', { class: 'input' + (mono ? ' font-mono !text-[12px]' : ''), type: 'text', spellcheck: 'false' });
        input.value = text;
        return { el: input, get: () => input.value };
      }

      // nos modos, os projetos cadastrados viram botões que põem e tiram a linha
      function picker(input) {
        const projects = [...new Set(systems.map((s) => s.project).filter(Boolean))].sort();
        const wrap = h('div', { class: 'flex flex-wrap gap-1.5' });
        const draw = () => wrap.replaceChildren(...[...projects, '*'].map((p) => h('button', {
          type: 'button',
          class: 'chip' + (lines(input.value).includes(p) ? ' acc' : ''),
          onclick: () => {
            const now = lines(input.value);
            input.value = (now.includes(p) ? now.filter((x) => x !== p) : [...now, p]).join('\n');
            input.dispatchEvent(new Event('input', { bubbles: true }));
          },
        }, p === '*' ? 'todo o resto' : p)));
        input.addEventListener('input', draw);
        draw();
        return wrap;
      }

      // validação e, nos sistemas, como a linha vai aparecer
      function drawPreview() {
        if (id === null) return;
        const v = values();
        const checks = [];
        const check = (ok, text, warn) => checks.push(h('div', { class: 'flex items-start gap-2' + (ok ? '' : warn ? ' text-warn' : ' text-err') },
          h('span', { class: ok ? 't-ok' : '' }, icon(ok ? 'check' : 'alert', 14)), h('span', {}, text)));
        const missing = kind.fields.filter((f) => f.required && !String(v[f.key] ?? '').trim()).map((f) => f.label);
        check(!missing.length, missing.length ? `Falta preencher: ${missing.join(', ')}` : 'Campos obrigatórios preenchidos');
        const cards = [];
        if (kind.id === 'sistemas') {
          const sid = String(v.id || '').trim();
          const clash = items.some((it) => it.id !== id && it.group === v.grupo && it.mode === v.modo && it.sub === sid);
          if (sid && !/^[A-Za-z0-9_-]+$/.test(sid)) check(false, 'Identificador: só letras, números, - e _');
          else check(!!sid && !clash, clash ? 'Já existe esse identificador no grupo e modo' : 'Identificador único no grupo e no modo');
          const opts = (k) => kind.fields.find((f) => f.key === k)?.options || [];
          check(opts('grupo').includes(v.grupo) && opts('modo').includes(v.modo), 'Grupo e modo cadastrados');
          const detect = lines(v.ports).length || String(v.check || '').trim();
          check(!!detect, detect ? 'O estado “no ar” será detectado' : 'Sem portas nem verificação: o estado “no ar” não será detectado', true);
          cards.push(h('div', { class: 'card' }, h('div', { class: 'lbl' }, 'Como aparece em Sistemas'),
            h('div', { class: 'mt-3 grid grid-cols-[10px_minmax(0,1fr)_auto] items-center gap-2.5 rounded-[10px] bg-inset px-3 py-2.5' },
              h('i', { class: 'dot' }),
              h('div', { class: 'min-w-0' }, h('b', { class: 'cut' }, String(v.name || sid || 'sem nome')), h('div', { class: 'cut mono mt-0.5 text-[11px] text-dim' }, String(v.url || v.description || sid))),
              R.chip('parado'))));
        }
        cards.push(h('div', { class: 'card flex-1' }, h('div', { class: 'lbl' }, 'Validação'), h('div', { class: 'mt-3 flex flex-col gap-2.5' }, checks)));
        preview.replaceChildren(...cards);
      }

      function changed() {
        const d = dirty();
        dirtyNote.style.visibility = d ? '' : 'hidden';
        if (discardBtn) discardBtn.disabled = !d && id !== '';
        drawPreview();
      }

      async function open(next, prefill) {
        const stored = await R.rpc('conf_get', { kind: kind.id, id: next });
        const data = prefill || stored;
        if (kind.id === 'modos') systems = await R.rpc('systems').catch(() => []);
        id = next;
        inputs = {};
        const sections = new Map();
        for (const f of kind.fields) {
          const c = control(f, data[f.key]);
          inputs[f.key] = c;
          const field = h(f.kind === 'bool' ? 'div' : 'label', { class: 'fld' + (WIDE.includes(f.key) || kind.id === 'arquivos' ? ' col-span-2' : '') },
            h('b', {}, f.label + (f.required ? ' *' : '')),
            c.el,
            kind.id === 'modos' && f.key === 'sistemas' && picker(c.el),
            f.help && h('small', {}, f.help));
          if (!sections.has(f.section)) sections.set(f.section, []);
          sections.get(f.section).push(field);
        }
        const title = id === '' ? 'Novo' : (items.find((i) => i.id === id) || {}).label || id;
        const cards = [...sections].map(([name, fields], i) => h('div', { class: 'card flex-none !px-4 !py-3.5' },
          h('div', { class: 'lbl mb-3' }, name || (i === 0 ? title : '')),
          h('div', { class: 'grid grid-cols-2 gap-x-3.5 gap-y-3 max-[1100px]:grid-cols-1' }, fields)));
        form.replaceChildren(...cards);
        form.scrollTop = 0;
        // o que foi pré-preenchido (duplicar) já conta como não salvo
        clean = prefill ? '' : JSON.stringify(values());

        discardBtn = R.btn('Descartar', discard);
        saveBtn = R.btn('Salvar', save, { tone: 'primary', kbd: 'Ctrl S' });
        bar.replaceChildren(...[
          kind.create && id !== '' && twice(h('button', { class: 'btn danger' }, 'Excluir'), 'Excluir', remove),
          kind.create && id !== '' && R.btn('Duplicar', duplicate),
          kind.ordered && id !== '' && R.iconBtn('arrow', 'Subir', () => move(-1), { tone: '-rotate-90' }),
          kind.ordered && id !== '' && R.iconBtn('arrow', 'Descer', () => move(1), { tone: 'rotate-90' }),
          h('div', { class: 'grow' }), dirtyNote, discardBtn, saveBtn,
        ].filter(Boolean));
        bar.style.display = '';
        preview.style.display = kind.id === 'arquivos' ? 'none' : '';
        changed();
        drawTree();
      }

      const create = () => { if (kind.create && leave()) open('').catch(fail); };
      function discard() {
        if (id === null || (dirty() && !confirm('Descartar as alterações?'))) return;
        if (id === '') blank();
        else open(id).catch(fail);
      }
      function duplicate() {
        const copy = values();
        const key = ['id', 'nome', 'name'].find((k) => k in copy);
        if (key) copy[key] = `${copy[key]}-copia`;
        open('', copy).catch(fail);
      }
      async function save() {
        if (id === null) return;
        try {
          const saved = await R.rpc('conf_save', { kind: kind.id, id, values: values() });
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

      function pick(k, keep) {
        kind = kinds.find((x) => x.id === k);
        query = '';
        search.input.value = '';
        load(keep).catch(fail);
      }

      form.replaceChildren(R.skeleton());
      bar.style.display = 'none';
      R.rpc('conf_kinds').then((k) => {
        kinds = k;
        // Sistemas pede "editar" ou "novo" por aqui
        const want = R.studioOpen;
        R.studioOpen = null;
        const start = want ? want.kind : k[0].id;
        const seg = R.seg(k.map((x) => [x.id, x.label]), start, (next) => {
          if (leave()) pick(next);
          else seg.set(kind.id);
        });
        tabs.replaceChildren(seg.el);
        pick(start, want ? want.id : null);
      }).catch(fail);

      return {
        el,
        keys: [['Ctrl S', 'salvar'], ['Ctrl N', 'novo'], ['Esc', 'descartar']],
        onKey: (e) => {
          const k = e.key.toLowerCase();
          if (e.ctrlKey && k === 's') save();
          else if (e.ctrlKey && k === 'n' && kind) create();
          else if (e.key === 'Escape' && id !== null) discard();
          else return false;
          return true;
        },
      };
    },
  };
})();
