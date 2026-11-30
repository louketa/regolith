// MR SMITH: a sala dos agentes do Claude Code (dados dos scripts do `~/.claude/scripts`, os mesmos do TUI)
(() => {
  const { h, icon } = R;
  const STATE = { working: ['acc', 'trabalhando'], attention: ['warn', 'precisa de você'], completed: ['ok', 'concluído'], idle: ['', 'ocioso'] };

  function ctxBar(snap) {
    const pct = snap.ctx_pct == null ? 0 : snap.ctx_pct;
    const bar = h('div', { class: 'bar', title: `${snap.ctx_used} / ${snap.ctx_size} tokens` }, h('i', { style: { width: Math.min(100, pct) + '%', background: pct > 80 ? 'var(--red)' : pct > 60 ? 'var(--yellow)' : '' } }));
    return h('div', {}, h('div', { style: { display: 'flex', justifyContent: 'space-between', fontSize: '11.5px', color: 'var(--dim)', marginBottom: '4px' } }, h('span', {}, 'contexto'), h('span', {}, snap.ctx_pct == null ? '—' : Math.round(pct) + '%')), bar);
  }

  function phases(list) {
    const total = list.reduce((a, p) => a + p.count, 0) || 1;
    return h('div', { class: 'phases', title: list.map((p) => `${p.phase} ${p.count}`).join(' · ') }, list.filter((p) => p.count).map((p) => h('i', { class: 'ph-' + p.phase, style: { width: (p.count / total) * 100 + '%' } })));
  }

  function agentRow(c, now, onOpen) {
    const [cls, label] = STATE[c.state] || STATE.idle;
    const s = c.snap;
    return h('div', { class: 'lrow hoverable', onclick: () => onOpen(c) },
      h('span', { class: 'chip ' + cls }, label), h('b', { class: 'l-main' }, `#${c.pane} · ${s.repo || c.profile || 'claude'}`),
      h('span', { class: 'l-sub' }, s.branch || ''), h('span', { class: 'l-wide' }, c.attention || c.request || '—'),
      h('span', { class: 'meta' }, s.ctx_pct == null ? '' : Math.round(s.ctx_pct) + '% ctx'), h('span', { class: 'meta' }, 'há ' + R.ago(c.last_ts, now)));
  }

  function agentCard(c, i, now, onOpen) {
    const [cls, label] = STATE[c.state] || STATE.idle;
    const s = c.snap;
    return h('div', { class: `card agent ${c.state}`, onclick: () => onOpen(c) },
      h('div', { class: 'desk' }, h('div', { class: 'bot' }, h('div', { class: 'head' }), h('div', { class: 'body' })), h('div', { class: 'monitor' }, h('div', { class: 'scr' }))),
      h('div', { class: 'info' },
        h('div', { class: 'top' }, h('b', {}, `#${c.pane} · ${c.profile || 'claude'}`), h('div', { style: { flex: 1 } }), h('span', { class: 'chip ' + cls }, label)),
        h('div', { class: 'req' }, c.attention || c.request || '—'),
        h('div', { style: { display: 'flex', gap: '8px', flexWrap: 'wrap' } },
          s.repo && h('span', { class: 'chip' }, `${s.repo}${s.branch ? ' · ' + s.branch : ''}`),
          s.dirty > 0 && h('span', { class: 'chip warn' }, `${s.dirty} alterados`),
          c.tool && c.state === 'working' && h('span', { class: 'chip acc' }, c.tool),
          c.subagents > 0 && h('span', { class: 'chip' }, `${c.subagents} sub-agentes`)),
        ctxBar(s),
        phases(c.phases),
        h('div', { style: { display: 'flex', justifyContent: 'space-between', color: 'var(--dim)', fontSize: '11.5px' } }, h('span', {}, `${c.tools} ferramentas · ${c.files_changed} arquivos`), h('span', {}, 'há ' + R.ago(c.last_ts, now)))));
  }

  // versão compacta para o painel `claude` da WTF
  R.smithMini = (d) => {
    if (d.error) return h('div', { class: 'err' }, d.error);
    if (!d.sessions.length) return h('div', { style: { color: 'var(--dim)' } }, 'nenhum agente ativo');
    return h('div', {}, d.sessions.map((c) => {
      const [cls, label] = STATE[c.state] || STATE.idle;
      return h('div', { class: 'item', onclick: () => R.go('smith') }, h('span', { class: 'chip ' + cls }, label), h('div', { class: 'tt' }, `#${c.pane} ${c.snap.repo || ''}`, h('div', { class: 'meta' }, c.request || '')));
    }));
  };

  R.views.smith = {
    label: 'Smith',
    icon: 'bot',
    render() {
      let mode = R.mode.get();
      const room = h('div', { class: 'room' });
      const count = h('p', {}, ' ');
      const back = h('div', { class: 'drawer-back' });
      const drawerBody = h('div', { style: { flex: 1, overflow: 'auto', display: 'flex', flexDirection: 'column', gap: '12px' } });
      const drawerTitle = h('h2', { style: { fontSize: '18px' } }, '');
      const drawer = h('div', { class: 'drawer' }, h('div', { style: { display: 'flex', alignItems: 'center', gap: '12px' } }, h('div', { style: { flex: 1 } }, h('div', { class: 'eyebrow' }, 'agente'), drawerTitle), h('button', { class: 'btn sm', onclick: close }, icon('close', 16), 'Fechar')), drawerBody);
      back.addEventListener('click', close);
      document.body.append(back, drawer);
      let openPane = null;
      let data = null;

      function close() {
        openPane = null;
        back.classList.remove('on');
        drawer.classList.remove('on');
      }
      function fillDrawer(c, now) {
        const s = c.snap;
        drawerTitle.textContent = `#${c.pane} · ${s.repo || c.profile}`;
        const kv = (k, v) => [h('span', {}, k), h('span', {}, v == null || v === '' ? '—' : v)];
        drawerBody.replaceChildren(
          h('div', { class: 'card' }, h('h3', {}, 'Pedido atual'), h('div', { class: 'daily-text', style: { fontSize: '13px' } }, c.request || '—')),
          h('div', { class: 'card' }, h('h3', {}, 'Sessão'), h('div', { class: 'kv' },
            ...kv('modelo', s.model), ...kv('versão', s.version), ...kv('pasta', s.cwd), ...kv('branch', s.branch),
            ...kv('git', `${s.dirty} sujos · ${s.commits} commits · +${s.ins}/-${s.del}`), ...kv('arquivos', `+${s.added} ~${s.modified} -${s.removed}`), ...kv('stack', (s.stack || []).join(', ')),
            ...kv('ferramenta', c.tool), ...kv('interações', c.interactions), ...kv('teste', c.running_test || (c.last_test ? `${c.last_test.failed ? 'falhou' : 'passou'}: ${c.last_test.command}` : ''))), ctxBar(s)),
          h('div', { class: 'card' }, h('h3', {}, 'Mapa do pedido'), phases(c.phases), h('div', { style: { marginTop: '10px' } }, c.phases.map((p) => h('div', { class: 'feed-line' }, h('span', { style: { width: '70px' } }, p.phase), h('span', {}, `${p.count}${p.failed ? ` (${p.failed} falhas)` : ''}`), h('span', { style: { color: 'var(--dim)' } }, (p.targets || []).slice(0, 3).join(', ')))))),
          h('div', { class: 'card' }, h('h3', {}, 'Últimos passos'), c.feed.length ? c.feed.map((st) => h('div', { class: 'feed-line' + (st.failed ? ' failed' : '') }, h('span', { style: { width: '70px' } }, st.phase), h('span', {}, st.tool), h('span', { style: { color: 'var(--dim)', overflow: 'hidden', textOverflow: 'ellipsis' } }, st.target))) : h('div', { style: { color: 'var(--dim)' } }, 'sem passos')));
      }

      const off = R.feed('claude', (d) => {
        data = d;
        count.textContent = d.error ? d.error : `${d.sessions.length} agentes · ${d.sessions.filter((c) => c.state === 'working').length} trabalhando`;
        const now = d.now || Date.now() / 1000;
        const sig = JSON.stringify(d.sessions.map((c) => [c.pane, c.state, c.request, c.tools, c.snap.ctx_pct, c.last_ts]));
        if (room._sig !== sig) {
          room._sig = sig;
          const openIt = (x) => { openPane = x.pane; fillDrawer(x, now); back.classList.add('on'); drawer.classList.add('on'); };
          room.className = mode === 'list' ? 'llist' : 'room';
          room.replaceChildren(...d.sessions.map((c, i) => (mode === 'list' ? agentRow(c, now, openIt) : agentCard(c, i, now, openIt))));
          if (!room._anim) { R.stagger(room, 60); room._anim = true; }
          if (!d.sessions.length) room.replaceChildren(h('div', { class: 'empty', style: { gridColumn: '1/-1' } }, icon('bot', 44), h('h2', {}, 'Ninguém na sala'), h('div', {}, 'Abra o Claude Code com os scripts do statusline e os agentes aparecem aqui.')));
          if (openPane) { const c = d.sessions.find((x) => x.pane === openPane); if (c) fillDrawer(c, now); }
        }
      });
      // o tópico "claude" não existe no backend como feed contínuo: atualiza por polling
      const stop = R.poll(async () => { const d = await R.rpc('claude'); R.last.claude = d; R.emit('claude', d); }, 2);

      const modeSeg = R.mode.seg((k) => { mode = k; room._sig = null; if (data) R.emit('claude', data); });
      const el = h('div', { class: 'screen' }, h('div', { class: 'page-head rise' }, h('div', {}, h('h1', {}, 'Mr Smith'), count), h('div', { class: 'grow' }), modeSeg.el), room);
      return { el, destroy: () => { off(); stop(); back.remove(); drawer.remove(); } };
    },
  };
})();
