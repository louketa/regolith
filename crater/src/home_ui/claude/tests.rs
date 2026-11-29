use super::*;
use crate::home_src::claude::Snap;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn th() -> Theme {
    Theme::GPU
}

fn text(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn session(profile: &str) -> Claude {
    Claude {
        pane: "1".into(),
        profile: profile.into(),
        state: AgentState::Working,
        state_ts: 1000.0,
        tool: "Edit".into(),
        subagents: 0,
        snap: Snap {
            profile: profile.into(),
            cwd: "/srv/app".into(),
            repo: "app".into(),
            branch: "feature/auth".into(),
            dirty: 1,
            commits: 4,
            stack: vec!["Laravel".into(), "Vue".into(), "PostgreSQL".into()],
            added: 12,
            modified: 8,
            removed: 0,
            ins: 842,
            del: 120,
            ctx_pct: Some(42.0),
            ctx_used: 84_000,
            ctx_size: 200_000,
            model: "Sonnet 5.5".into(),
            version: "2.1.318".into(),
        },
        request: "implementar login".into(),
        request_ts: Some(900.0),
        first_ts: Some(800.0),
        last_ts: Some(1000.0),
        interactions: 8,
        phases: vec![
            PhaseInfo {
                phase: Phase::Explore,
                count: 12,
                failed: 0,
                targets: vec!["a".into(), "b".into()],
            },
            PhaseInfo {
                phase: Phase::Implement,
                count: 4,
                failed: 0,
                targets: vec!["x/auth.rb".into()],
            },
            PhaseInfo {
                phase: Phase::Test,
                count: 1,
                failed: 1,
                targets: vec!["rspec".into()],
            },
        ],
        running_test: Some("rspec".into()),
        last_test: None,
        attention: None,
        files_read: 2,
        files_changed: 1,
        tools: 3,
        feed: vec![
            Step {
                phase: Phase::Explore,
                tool: "Read".into(),
                target: "/srv/app/src/a.rb".into(),
                failed: false,
            },
            Step {
                phase: Phase::Implement,
                tool: "Edit".into(),
                target: "auth.rb".into(),
                failed: false,
            },
        ],
        activity: vec![
            0, 1, 3, 2, 0, 5, 1, 0, 0, 2, 4, 1, 0, 0, 3, 2, 1, 0, 6, 2, 1, 0, 0, 4,
        ],
    }
}

fn one(view: ClaudeView) -> String {
    let v = vec![session("EMPRESA")];
    text(&lines(view, &v, 0, &th(), 1000, (60, 20)))
}

fn two() -> Vec<Claude> {
    let mut personal = session("PESSOAL");
    personal.pane = "2".into();
    personal.snap.ctx_pct = Some(88.0);
    personal.snap.ctx_used = 880_000;
    personal.snap.ctx_size = 1_000_000;
    personal.state = AgentState::Attention;
    personal.attention = Some("permissão".into());
    vec![session("EMPRESA"), personal]
}

const STATES: [AgentState; 4] = [
    AgentState::Idle,
    AgentState::Working,
    AgentState::Attention,
    AgentState::Completed,
];

#[test]
fn every_state_has_a_4_frame_animation_of_one_size_that_scales_to_the_requested_cells() {
    let idle = load_anim(AgentState::Idle).expect("idle sem animação");
    for st in STATES {
        let a = load_anim(st).unwrap_or_else(|| panic!("{st:?} sem animação"));
        assert_eq!(a.frames.len(), 4, "{st:?}");
        assert_eq!(
            (a.w, a.h),
            (idle.w, idle.h),
            "{st:?}: the four states share one size, or the card jumps when the state changes"
        );
        for frame in 0..4 {
            for (cols, rows) in [(32, 22), (16, 11), (8, 6)] {
                let p = portrait_lines(st, frame, cols, rows, None);
                assert_eq!(p.len(), rows);
                assert!(p.iter().all(|l| l.spans.len() == cols));
            }
        }
    }
}

/// Whatever the art is (a new set of GIFs changes it), the rows a width needs keep its proportion: two pixel rows per
/// text row, so a square-ish picture is not stretched.
#[test]
fn the_rows_a_portrait_needs_keep_the_proportion_of_the_art() {
    let a = load_anim(AgentState::Idle).unwrap();
    for cols in [8usize, 16, 32] {
        let rows = portrait_rows(cols);
        let pixel_rows = cols as f64 * a.h as f64 / a.w as f64;
        assert!(
            rows as f64 * 2.0 >= pixel_rows && (rows as f64 - 1.0) * 2.0 < pixel_rows,
            "{cols} cols -> {rows} rows for {pixel_rows:.1} pixel rows"
        );
    }
}

/// Any glyph the portrait paints with: a quadrant or a sextant (the full and half blocks are in both sets).
fn is_block_glyph(c: char) -> bool {
    QUADRANTS[1..].contains(&c) || ('\u{1FB00}'..='\u{1FB3B}').contains(&c)
}

#[test]
fn quadrant_cells_repaint_exactly_the_two_colour_pixels_they_were_given() {
    let (r, b) = ([200, 0, 0], [0, 0, 200]);
    for q in [
        [r, r, r, r],
        [r, r, b, b],
        [r, b, r, b],
        [r, b, b, b],
        [b, b, b, r],
        [b, r, r, b],
    ] {
        let (g, fg, bg) = quadrant_cell(q);
        let mask = QUADRANTS.iter().position(|c| *c == g).unwrap();
        let painted: Vec<[u8; 3]> = (0..4)
            .map(|i| if (mask >> i) & 1 == 1 { fg } else { bg })
            .collect();
        assert_eq!(painted, q.to_vec(), "{g}");
    }
}

#[test]
fn frames_advance_at_the_pace_of_each_gif_and_wrap_around() {
    // working 180 ms/frame, completed and attention 350 ms, idle 650 ms; 4 frames each
    assert_eq!(frame_index(AgentState::Working, 0, 4), 0);
    assert_eq!(frame_index(AgentState::Working, 179, 4), 0);
    assert_eq!(frame_index(AgentState::Working, 180, 4), 1);
    assert_eq!(
        frame_index(AgentState::Working, 180 * 4, 4),
        0,
        "dá a volta"
    );
    assert_eq!(frame_index(AgentState::Attention, 700, 4), 2);
    assert_eq!(frame_index(AgentState::Completed, 1049, 4), 2);
    assert_eq!(frame_index(AgentState::Idle, 650 * 3, 4), 3);
    assert_eq!(
        frame_index(AgentState::Idle, 99999, 0),
        0,
        "sem quadros não quebra"
    );
}

#[test]
fn the_frames_of_one_state_are_not_all_the_same_picture() {
    for st in [
        AgentState::Working,
        AgentState::Attention,
        AgentState::Completed,
    ] {
        let a = load_anim(st).unwrap();
        assert!(a.frames.windows(2).any(|w| w[0] != w[1]), "{st:?} parado");
    }
}

#[test]
fn git_card_shows_branch_state_and_commits() {
    let t = one(ClaudeView::Git);
    assert!(
        t.contains("feature/auth") && t.contains("Dirty (1)") && t.contains("4 commits"),
        "{t}"
    );
    let mut clean = vec![session("EMPRESA")];
    clean[0].snap.dirty = 0;
    assert!(text(&lines(ClaudeView::Git, &clean, 0, &th(), 1000, (40, 5))).contains("✓ Clean"));
    clean[0].snap.branch.clear();
    assert!(
        text(&lines(ClaudeView::Git, &clean, 0, &th(), 1000, (40, 5))).contains("sem repo git")
    );
}

#[test]
fn stack_chips_have_an_icon_each_and_wrap_without_splitting_a_chip() {
    let t = one(ClaudeView::Stack);
    for (name, icon) in [
        ("Laravel", "\u{e73f}"),
        ("Vue", "\u{e6a0}"),
        ("PostgreSQL", "\u{e76e}"),
    ] {
        assert!(
            t.contains(name) && t.contains(icon),
            "{name} sem ícone em {t}"
        );
    }
    // narrow: chips move to another row, none is cut
    let v = vec![session("EMPRESA")];
    let narrow = lines(ClaudeView::Stack, &v, 0, &th(), 1000, (20, 10));
    let rows: Vec<String> = narrow
        .iter()
        .map(|l| text(std::slice::from_ref(l)))
        .filter(|s| !s.trim().is_empty())
        .collect();
    assert!(rows.len() >= 2, "{rows:?}");
    assert!(rows.iter().any(|r| r.contains("PostgreSQL")));
    let mut none = v.clone();
    none[0].snap.stack.clear();
    assert!(
        text(&lines(ClaudeView::Stack, &none, 0, &th(), 1000, (40, 5))).contains("não detectada")
    );
}

#[test]
fn every_known_stack_name_has_its_own_or_a_generic_icon() {
    assert_eq!(tech_icon("Vue").0, "\u{e6a0}");
    assert_eq!(tech_icon("Laravel").0, "\u{e73f}");
    assert_eq!(tech_icon("coisa-desconhecida").0, "\u{f121}");
}

#[test]
fn context_shows_one_bar_per_session_with_their_accounts() {
    let v = two();
    let t = text(&lines(ClaudeView::Context, &v, 0, &th(), 1000, (60, 6)));
    assert!(t.contains("EMPRESA") && t.contains("PESSOAL"), "{t}");
    assert!(t.contains(" 42%") && t.contains(" 88%"), "{t}");
    assert!(
        t.contains("84k / 200k tokens") && t.contains("880k / 1.0M tokens"),
        "{t}"
    );
    // the selected session carries the marker
    assert!(t.lines().next().unwrap().starts_with('▸'));
    let sel = text(&lines(ClaudeView::Context, &v, 1, &th(), 1000, (60, 6)));
    assert!(sel.lines().nth(2).unwrap().starts_with('▸'), "{sel}");
}

#[test]
fn context_drops_the_token_lines_when_there_is_no_height() {
    let t = text(&lines(ClaudeView::Context, &two(), 0, &th(), 1000, (60, 2)));
    assert_eq!(t.lines().count(), 2, "{t}");
}

#[test]
fn model_card_has_bar_tokens_and_the_model_chip() {
    let t = one(ClaudeView::Model);
    assert!(
        t.contains("42%")
            && t.contains("84k / 200k tokens")
            && t.contains("Modelo atual:")
            && t.contains(" Sonnet 5.5 "),
        "{t}"
    );
}

#[test]
fn context_bar_colors_follow_the_level() {
    let th = th();
    assert_eq!(level(10.0, &th), th.ok);
    assert_eq!(level(70.0, &th), th.warn);
    assert_eq!(level(90.0, &th), th.bad);
}

#[test]
fn tokens_are_short() {
    assert_eq!(
        (tokens(950), tokens(84_000), tokens(21_000_000)),
        ("950".into(), "84k".into(), "21.0M".into())
    );
}

#[test]
fn feed_reads_like_the_terminal_with_the_prompt_and_the_steps() {
    let t = one(ClaudeView::Feed);
    assert!(
        t.contains("❯ You  implementar login") && t.contains("Claude"),
        "{t}"
    );
    assert!(
        t.contains("Lendo …/src/a.rb") && t.contains("Editando auth.rb"),
        "{t}"
    );
    assert!(t.contains("Executando testes rspec"), "{t}");
}

#[test]
fn feed_keeps_the_newest_steps_when_short_of_height() {
    let v = vec![session("EMPRESA")];
    let t = text(&lines(ClaudeView::Feed, &v, 0, &th(), 1000, (60, 5)));
    assert_eq!(t.lines().count(), 5, "{t}");
    assert!(
        t.contains("Executando testes") && !t.contains("Lendo"),
        "{t}"
    );
}

#[test]
fn map_marks_the_running_test_and_the_failure() {
    let t = one(ClaudeView::Map);
    assert!(
        t.contains("● Sua solicitação") && t.contains("│ implementar login"),
        "{t}"
    );
    assert!(
        t.contains("Exploração de código") && t.contains("Lendo 2 arquivos · 12 buscas/leituras"),
        "{t}"
    );
    assert!(t.contains("1 arquivo(s): auth.rb"), "{t}");
    assert!(
        t.contains("Testes  Em andamento")
            && t.contains("1 com falha")
            && t.contains("executando agora"),
        "{t}"
    );
    assert!(t.contains("atividades observadas"), "{t}");
}

#[test]
fn map_without_a_request_says_so() {
    let mut v = vec![session("EMPRESA")];
    v[0].request.clear();
    assert!(
        text(&lines(ClaudeView::Map, &v, 0, &th(), 1000, (60, 9))).contains("sem pedido rastreado")
    );
}

#[test]
fn quick_info_reports_tests_subagents_and_sessions() {
    let mut v = two();
    let t = text(&lines(ClaudeView::Quick, &v, 0, &th(), 1000, (50, 8)));
    assert!(
        t.contains("Testes: rodando rspec")
            && t.contains("Subagentes: nenhum")
            && t.contains("Commits: 4 na sessão"),
        "{t}"
    );
    assert!(
        t.contains("Atenção: nada pendente") && t.contains("Sessões: 2 · 1 empresa · 1 pessoal"),
        "{t}"
    );
    v[0].running_test = None;
    v[0].last_test = Some(crate::home_src::claude::TestRun {
        command: "rspec".into(),
        failed: true,
        ts: 1000.0,
    });
    v[0].subagents = 3;
    let t = text(&lines(ClaudeView::Quick, &v, 0, &th(), 1000, (50, 8)));
    assert!(
        t.contains("Testes: falhou") && t.contains("Subagentes: 3 ativo(s)"),
        "{t}"
    );
    let t = text(&lines(ClaudeView::Quick, &v, 1, &th(), 1000, (50, 8)));
    assert!(t.contains("Atenção: permissão"), "{t}");
}

#[test]
fn changes_and_session_cards() {
    let t = one(ClaudeView::Changes);
    assert!(
        t.contains("12")
            && t.contains("arquivos adicionados")
            && t.contains("842")
            && t.contains("linhas removidas"),
        "{t}"
    );
    let t = one(ClaudeView::Session);
    assert!(
        t.contains("Interações: 8")
            && t.contains("Tempo ativo: 00:03:20")
            && t.contains("Modelo: Sonnet 5.5"),
        "{t}"
    );
}

#[test]
fn agent_text_reflects_each_sessions_real_state() {
    let v = two();
    let t = text(&agent_text(&v[0], 0, true, 2, &th(), 1000, 40));
    assert!(
        t.contains("▸ ") && t.contains("EMPRESA") && t.contains("● WORKING") && t.contains("Edit"),
        "{t}"
    );
    assert!(
        t.contains("“implementar login”") && t.contains("3 arq · 3 tools · 00:01:40"),
        "{t}"
    );
    let t = text(&agent_text(&v[1], 1, false, 2, &th(), 1000, 40));
    assert!(
        !t.contains("▸")
            && t.contains("PESSOAL")
            && t.contains("● ATENÇÃO")
            && t.contains("permissão"),
        "{t}"
    );
    // a long-idle "working" is shown as idle, not as a spinner forever
    let t = text(&agent_text(&v[0], 0, true, 2, &th(), 5000, 40));
    assert!(t.contains("● IDLE"), "{t}");
    let mut s = v[0].clone();
    s.subagents = 2;
    assert!(
        text(&agent_text(&s, 0, true, 1, &th(), 1000, 40)).contains("2 subagente(s) trabalhando")
    );
}

#[test]
fn header_card() {
    let t = one(ClaudeView::Header);
    assert!(
        t.contains("Claude Code v2.1.318") && t.contains("Sonnet 5.5") && t.contains("/srv/app"),
        "{t}"
    );
}

#[test]
fn chart_bars_follow_the_data_and_the_tallest_fills_the_top_row() {
    let c = chart_lines(&[0, 2, 4], 2, Color::Green, Color::Gray);
    assert_eq!(c.len(), 2);
    let top: String = c[0].spans.iter().map(|s| s.content.as_ref()).collect();
    let bottom: String = c[1].spans.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(top, "  █");
    assert_eq!(bottom, "▁██");
}

#[test]
fn hms_formats_and_never_goes_negative() {
    assert_eq!(
        (hms(72), hms(3725), hms(-5)),
        ("00:01:12".into(), "01:02:05".into(), "00:00:00".into())
    );
}

fn render(view: ClaudeView, sessions: &[Claude], w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw(f, f.area(), view, sessions, None, &th(), 1000))
        .unwrap();
    let buf = term.backend().buffer().clone();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn overview_bar_has_info_branch_and_chips_side_by_side() {
    let s = render(ClaudeView::Overview, &[session("EMPRESA")], 120, 5);
    assert!(!s.contains("███████"), "no logo: {s}");
    let l = s
        .lines()
        .find(|l| l.contains("Claude Code v2.1.318"))
        .expect("título");
    assert!(l.contains('│'), "{s}");
    assert!(
        s.contains("feature/auth")
            && s.contains("Laravel")
            && s.contains("Vue")
            && s.contains("PostgreSQL"),
        "{s}"
    );
    // narrow bars keep the information
    let n = render(ClaudeView::Overview, &[session("EMPRESA")], 70, 5);
    assert!(n.contains("Claude Code v2.1.318"), "{n}");
}

#[test]
fn agents_card_draws_the_room_of_the_selected_account_and_the_header_lists_both() {
    let v = two();
    let s = render(ClaudeView::Agent, &v, 44, 9);
    assert!(
        s.contains("EMPRESA") && s.contains("PESSOAL") && s.contains("h/l troca"),
        "{s}"
    );
    assert!(s.contains('▀'), "room pixels: {s}");
    // one desk line per session of the room on screen: the other account's state is not here
    assert!(s.contains("● WORKING") != s.contains("● ATENÇÃO"), "{s}");
    // short card: the room shrinks but is still drawn
    let short = render(ClaudeView::Agent, &v, 44, 9);
    assert!(short.contains('▀') && short.contains("PESSOAL"), "{short}");
}

/// A wide, tall card gets the 3D room: sextant pixels, a label under each desk and both accounts in the header.
#[test]
fn a_wide_card_draws_the_3d_room_with_a_label_per_desk() {
    let s = render(ClaudeView::Agent, &two(), 150, 20);
    assert!(
        s.contains("EMPRESA")
            && s.contains("PESSOAL")
            && s.contains("● WORKING")
            && s.contains("● ATENÇÃO"),
        "{s}"
    );
    assert!(s.contains("e visual"), "{s}");
}

/// A tall card gets the isometric room: both accounts in it, the header lists both and no "h/l" per-account badge swap.
#[test]
fn a_tall_card_draws_the_isometric_room_with_both_accounts() {
    let s = render(ClaudeView::Agent, &two(), 40, 16);
    assert!(
        s.contains('▀') && s.contains("EMPRESA") && s.contains("PESSOAL"),
        "{s}"
    );
    assert!(s.contains("● WORKING") && s.contains("● ATENÇÃO"), "{s}");
}

/// `h`/`l` change the selected session, and with it the room: each account has its own.
#[test]
fn the_agents_card_switches_room_with_the_selected_session() {
    let v = two();
    let shot = |sel: usize| {
        let mut term = Terminal::new(TestBackend::new(44, 9)).unwrap();
        term.draw(|f| draw(f, f.area(), ClaudeView::Agent, &v, Some(sel), &th(), 1000))
            .unwrap();
        let buf = term.backend().buffer().clone();
        (0..9)
            .map(|y| {
                (0..44)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (first, second) = (shot(0), shot(1));
    assert!(
        first.contains("WORKING") && !first.contains("ATENÇÃO"),
        "{first}"
    );
    assert!(
        second.contains("ATENÇÃO") && !second.contains("WORKING"),
        "{second}"
    );
}

/// Too small for a room (it needs a header and 6 rows): a one-line hint, the old portrait stays disabled.
#[test]
fn a_card_too_small_for_the_room_shows_a_hint_and_no_portrait() {
    let v = two();
    for (w, h) in [(44, 6), (14, 14)] {
        let s = render(ClaudeView::Agent, &v, w, h);
        assert!(!s.contains('▀') && !s.contains("● ATENÇÃO"), "{s}");
    }
}

#[test]
fn changes_card_draws_the_activity_chart_only_when_there_is_room() {
    let wide = render(ClaudeView::Changes, &[session("EMPRESA")], 70, 5);
    assert!(
        wide.contains("arquivos adicionados") && wide.contains('█'),
        "{wide}"
    );
    let narrow = render(ClaudeView::Changes, &[session("EMPRESA")], 36, 5);
    assert!(
        narrow.contains("arquivos adicionados") && !narrow.contains('█'),
        "{narrow}"
    );
}

#[test]
fn no_sessions_says_how_to_start_one() {
    assert!(render(ClaudeView::Map, &[], 70, 3).contains("nenhuma sessão do Claude rastreada"));
}

#[test]
fn each_agent_gets_a_stable_number_and_its_pane() {
    let v = two();
    let first = text(&agent_text(&v[0], 0, true, 2, &th(), 1000, 60));
    let second = text(&agent_text(&v[1], 1, false, 2, &th(), 1000, 60));
    assert!(
        first.contains("#1 ")
            && first.contains("EMPRESA")
            && first.contains(&format!("pane {}", v[0].pane)),
        "{first}"
    );
    assert!(
        second.contains("#2 ")
            && second.contains("PESSOAL")
            && second.contains(&format!("pane {}", v[1].pane)),
        "{second}"
    );
    // same sessions, same numbers on the next redraw
    assert_eq!(
        second,
        text(&agent_text(&v[1], 1, false, 2, &th(), 1000, 60))
    );
    // narrow: the number and the chips stay, the pane id is what gives way
    let narrow = text(&agent_text(&v[1], 1, false, 2, &th(), 1000, 24));
    assert!(
        narrow.contains("#2 ") && narrow.contains("PESSOAL") && !narrow.contains("pane"),
        "{narrow}"
    );
}

#[test]
fn a_lone_agent_keeps_its_portrait_in_a_card_too_small_for_the_big_one() {
    let v = vec![session("work")];
    for (w, h) in [
        (34u16, 14u16),
        (36, 14),
        (38, 14),
        (44, 14),
        (40, 9),
        (38, 8),
        (40, 7),
    ] {
        let s = render(ClaudeView::Agent, &v, w, h);
        assert!(s.chars().any(is_block_glyph), "{w}x{h}: {s}");
        assert!(!s.contains("fora da tela"), "{w}x{h}: {s}");
    }
}

#[test]
fn every_sextant_mask_has_its_own_glyph_in_unicodes_order() {
    let all: Vec<char> = (0..64).map(sextant_glyph).collect();
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 64, "one glyph per mask");
    assert_eq!(
        (all[0], all[63], all[21], all[42]),
        (' ', '█', '▌', '▐'),
        "the four cells Unicode keeps outside the block"
    );
    assert_eq!(
        (all[1], all[2], all[3]),
        ('\u{1FB00}', '\u{1FB01}', '\u{1FB02}'),
        "upper-left, upper-right, both"
    );
    assert_eq!(
        (all[20], all[22], all[41], all[43], all[62]),
        (
            '\u{1FB13}',
            '\u{1FB14}',
            '\u{1FB27}',
            '\u{1FB28}',
            '\u{1FB3B}'
        ),
        "the skips at the halves"
    );
    assert!(all.iter().all(|c| *c == ' ' || is_block_glyph(*c)));
}

#[test]
fn sextant_cells_repaint_exactly_the_two_colour_pixels_they_were_given() {
    let (r, b) = ([200, 0, 0], [0, 0, 200]);
    for q in [
        [r; 6],
        [r, r, r, r, b, b],
        [r, b, r, b, r, b],
        [b, b, b, b, b, r],
        [r, b, b, r, r, b],
        [b, r, b, b, b, b],
    ] {
        let (g, fg, bg) = sextant_cell(q);
        let mask = (0..64).find(|m| sextant_glyph(*m) == g).unwrap();
        let painted: Vec<[u8; 3]> = (0..6)
            .map(|i| if (mask >> i) & 1 == 1 { fg } else { bg })
            .collect();
        assert_eq!(painted, q.to_vec(), "{g}");
    }
}

#[test]
fn the_portrait_uses_sextants_and_the_quadrant_fallback_still_draws_the_old_way() {
    let line = |ls: &[Line]| {
        ls.iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
            .collect::<String>()
    };
    for st in STATES {
        let sext = portrait_cells(st, 0, 12, 9, true, None);
        let quad = portrait_cells(st, 0, 12, 9, false, None);
        assert_eq!((sext.len(), quad.len()), (9, 9), "same cells either way");
        assert!(
            line(&sext)
                .chars()
                .any(|c| ('\u{1FB00}'..='\u{1FB3B}').contains(&c)),
            "{st:?}: sextants in use"
        );
        assert!(
            line(&quad).chars().all(|c| QUADRANTS.contains(&c)),
            "{st:?}: the fallback only has quadrants"
        );
    }
}

#[test]
fn sharpening_raises_edge_contrast_and_keeps_the_size() {
    // a vertical edge: dark | light
    let (d, l) = ([40u8, 40, 40], [200u8, 200, 200]);
    let grid: Vec<[u8; 3]> = (0..4).flat_map(|_| [d, d, l, l]).collect();
    let out = sharpen(&grid, 4, 4);
    assert_eq!(out.len(), grid.len());
    assert!(
        out[1][0] < d[0] && out[2][0] > l[0],
        "the edge pixels overshoot to either side: {:?} {:?}",
        out[1],
        out[2]
    );
    // a flat picture only gets the contrast gain around the pivot
    let flat = sharpen(&[[96, 96, 96]; 9], 3, 3);
    assert!(flat.iter().all(|p| *p == [96, 96, 96]));
}

#[test]
fn only_the_green_of_the_art_takes_the_theme_hue_and_brightness_is_kept() {
    let magenta = rgb_to_hsv([255, 0, 128]).0;
    for rain in [[0u8, 200, 60], [0, 255, 65], [20, 90, 40], [30, 160, 30]] {
        let out = recolor_rain(rain, magenta);
        let (h, _, v) = rgb_to_hsv(out);
        assert!((h - magenta).abs() < 6.0, "{rain:?} -> {out:?}: hue {h}");
        assert!(
            (v - rgb_to_hsv(rain).2).abs() < 0.02,
            "{rain:?} -> {out:?}: brightness must stay"
        );
    }
    // skin, cream shirt, greys and a black stay exactly as drawn
    for keep in [
        [220u8, 170, 130],
        [230, 220, 170],
        [90, 90, 90],
        [0, 0, 0],
        [255, 255, 255],
        [150, 100, 60],
    ] {
        assert_eq!(recolor_rain(keep, magenta), keep);
    }
}

#[test]
fn a_green_theme_leaves_the_rain_where_it_is() {
    let green = rgb_to_hsv([0, 255, 65]).0;
    for rain in [[0u8, 200, 60], [20, 90, 40], [0, 255, 65]] {
        let out = recolor_rain(rain, green);
        assert!(
            out.iter().zip(rain).all(|(a, b)| a.abs_diff(b) <= 25),
            "{rain:?} -> {out:?}"
        );
    }
}

#[test]
fn hsv_round_trips_and_the_accent_hue_needs_a_real_colour() {
    for c in [
        [200u8, 30, 90],
        [10, 200, 220],
        [250, 250, 40],
        [128, 128, 128],
    ] {
        let (h, s, v) = rgb_to_hsv(c);
        let back = hsv_to_rgb(h, s, v);
        assert!(
            c.iter().zip(back).all(|(a, b)| a.abs_diff(b) <= 1),
            "{c:?} -> {back:?}"
        );
    }
    let mut th = Theme::GPU;
    assert!(accent_hue(&th).is_some());
    th.accent = Color::Rgb(120, 120, 120);
    assert_eq!(accent_hue(&th), None, "grey has no hue");
    th.accent = Color::Rgb(40, 10, 20);
    assert_eq!(accent_hue(&th), None, "too dark to take a hue from");
    th.accent = Color::Green;
    assert_eq!(accent_hue(&th), None, "not truecolor");
}

#[test]
fn the_rain_recolor_changes_the_portrait_only_when_asked_and_keeps_its_size() {
    for st in STATES {
        let plain = portrait_cells(st, 0, 12, 9, true, None);
        let pink = portrait_cells(st, 0, 12, 9, true, Some(330.0));
        assert_eq!((plain.len(), pink.len()), (9, 9));
        assert_ne!(plain, pink, "{st:?}: the green is repainted");
        assert_eq!(
            plain,
            portrait_cells(st, 0, 12, 9, true, None),
            "no rain hue = as before"
        );
    }
}

#[test]
fn usage_bar_has_ten_cells_colored_by_position() {
    let th = th();
    let spans = bar(100.0, &th);
    let full: String = spans.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(full, "▰".repeat(10));
    assert_eq!(spans[0].style.fg, Some(th.ok));
    assert_eq!(spans[5].style.fg, Some(th.warn));
    assert_eq!(spans[9].style.fg, Some(th.bad));
    let half: String = bar(42.0, &th).iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(half, "▰▰▰▰▱▱▱▱▱▱");
}

#[test]
fn the_focus_card_shows_what_runs_now_and_the_session() {
    let mut c = session("EMPRESA");
    c.request = "arruma o bug do login".into();
    c.running_test = Some("cargo test".into());
    c.subagents = 2;
    let mut term = Terminal::new(TestBackend::new(100, 34)).unwrap();
    term.draw(|f| room3d::panel(f, f.area(), &[c], 0, &th(), 1000))
        .unwrap();
    let buf = term.backend().buffer().clone();
    let text: String = (0..34)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buf[(x, y)].symbol().to_string())
        .collect();
    for want in [
        "Agora",
        "Rodando",
        "Sessão",
        "Mudanças",
        "Contexto",
        "cargo test",
        "2 ativo",
    ] {
        assert!(text.contains(want), "falta {want:?}");
    }
}
