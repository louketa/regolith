use crate::app::{App, Level, Popup, Tab};
use crate::gpu::{self, state::DaemonStatus};
use crate::pstates;
use crate::qwen;
use crate::renders;
use crate::ui;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

/// Draws the GPU/QWEN screen inside `area`. `leading` are inactive tab names of the host app,
/// shown before the Modo tabs and `trailing` after them, so host and screen share one tab strip.
pub fn draw(f: &mut Frame, area: Rect, app: &App, leading: &[&str], trailing: &[&str]) {
    let th = app.theme();
    let banner = banner_for(app);
    let [banner_area, tabs, body, status, help] = Layout::vertical([
        Constraint::Length(banner.is_some() as u16),
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    if let Some((text, color)) = banner {
        f.render_widget(
            Paragraph::new(text).style(
                Style::default()
                    .fg(Color::Black)
                    .bg(color)
                    .add_modifier(Modifier::BOLD),
            ),
            banner_area,
        );
    }

    let tab_span = |name: &str, active: bool| {
        if active {
            Span::styled(
                format!(" {name} "),
                Style::default()
                    .fg(Color::Black)
                    .bg(th.accent)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!(" {name} "), th.muted())
        }
    };
    f.render_widget(
        Paragraph::new(Line::from(
            leading
                .iter()
                .flat_map(|name| [tab_span(name, false), Span::raw(" ")])
                .chain([tab_span("MODOS", true), Span::raw(" ")])
                .chain(
                    trailing
                        .iter()
                        .flat_map(|name| [tab_span(name, false), Span::raw(" ")]),
                )
                // the screen's own info goes after every tab, so the strip reads left to right
                .chain([
                    Span::styled(
                        if app.sections.contains(&Tab::Pstates) {
                            "  RTX 3080 - contorno de P-state defeituoso"
                        } else {
                            "  trava de clocks"
                        },
                        th.muted(),
                    ),
                    Span::styled(
                        app.engine
                            .as_ref()
                            .map(|e| format!("   tema: {}", e.name))
                            .unwrap_or_default(),
                        th.muted(),
                    ),
                ])
                .collect::<Vec<_>>(),
        )),
        tabs,
    );

    // Stacked sections, one bar each (the visible ones, in `Tab::ORDER`); the open one is followed by its full screen.
    let mut constraints = Vec::new();
    for &t in &app.sections {
        constraints.push(Constraint::Length(1));
        if t == app.tab {
            constraints.push(Constraint::Min(8));
        }
    }
    let areas = Layout::vertical(constraints).split(body);
    let mut next = 0;
    for &t in &app.sections {
        draw_section_bar(f, areas[next], app, t);
        next += 1;
        if t == app.tab {
            let section = areas[next];
            next += 1;
            match t {
                Tab::Gpu => gpu::view::draw(f, section, app),
                Tab::Pstates => pstates::view::draw(f, section, app),
                Tab::Qwen => qwen::view::draw(f, section, app),
                Tab::Renders => renders::view::draw(f, section, app),
            }
        }
    }

    let (text, level) = &app.status;
    let color = match level {
        Level::Info => th.muted,
        Level::Ok => th.ok,
        Level::Warn => th.warn,
        Level::Error => th.bad,
    };
    f.render_widget(
        Paragraph::new(format!(" {text}")).style(Style::default().fg(color)),
        status,
    );

    let hints: &[(&str, &str)] = match app.tab {
        Tab::Gpu => &[
            ("↑↓", "navegar"),
            ("⏎", "aplicar"),
            ("a", "auto"),
            ("r", "retomada"),
            ("X", "desligar prot."),
            ("tab", "painel"),
            ("h/l", "seção"),
            ("[ ]", "aba"),
            ("?", "ajuda"),
            ("q", "sair"),
        ],
        Tab::Pstates => &[
            ("tab", "painel"),
            ("h/l", "seção"),
            ("[ ]", "aba"),
            ("?", "ajuda"),
            ("q", "sair"),
        ],
        Tab::Qwen => &[
            ("↑↓", "navegar"),
            ("⏎", "aplicar"),
            ("i", "iniciar"),
            ("x", "parar"),
            ("d/t", "defesa/ataque"),
            ("tab", "painel"),
            ("h/l", "seção"),
            ("[ ]", "aba"),
            ("?", "ajuda"),
            ("q", "sair"),
        ],
        Tab::Renders if app.renders_detail.is_some() => &[
            ("esc", "voltar"),
            ("↑↓", "rolar saída"),
            ("PgUp/PgDn", "10 linhas"),
            ("End", "ao vivo"),
            ("q", "sair"),
        ],
        Tab::Renders => &[
            ("↑↓", "item"),
            ("⏎", "detalhes"),
            ("tab", "painel"),
            ("h/l", "seção"),
            ("[ ]", "aba"),
            ("?", "ajuda"),
            ("q", "sair"),
        ],
    };
    let mut spans = vec![Span::raw(" ")];
    for (k, d) in hints {
        spans.push(Span::styled(*k, th.bold(th.accent)));
        spans.push(Span::styled(format!(" {d}  "), th.muted()));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), help);

    draw_popup(f, app);
}

/// One section's bar: open (▾, filled) or folded (▸), with a live one-line summary.
fn draw_section_bar(f: &mut Frame, area: Rect, app: &App, section: Tab) {
    let th = app.theme_for(section);
    let (name, summary) = match section {
        Tab::Gpu => (
            "MODO GPU",
            app.gpu.as_ref().and_then(|g| g.sample.as_ref()).map_or(
                "sem leitura".to_string(),
                |s| {
                    format!(
                        "{} · memória {} MHz · {:.0} W",
                        s.pstate, s.mem_mhz, s.watts
                    )
                },
            ),
        ),
        Tab::Pstates => (
            "P-STATES",
            match app.pstate_report().current {
                None => "sem leitura".to_string(),
                Some(c) => format!(
                    "{} · {} · há {}",
                    c.pstate,
                    c.title.to_lowercase(),
                    crate::pstates::model::fmt_dur(c.since_secs)
                ),
            },
        ),
        Tab::Renders => (
            "RENDERS",
            match &app.renders {
                None => "sem leitura".to_string(),
                Some(r) => match r.active().count() {
                    0 => "nada rodando".to_string(),
                    n => format!("{n} na GPU"),
                },
            },
        ),
        Tab::Qwen => (
            "MODO QWEN",
            match app
                .qwen
                .as_ref()
                .map(|q| (&q.server.phase, q.server.active_profile))
            {
                None => "sem leitura".to_string(),
                Some((qwen::server::Phase::Down, _)) => "PARADO".to_string(),
                Some((qwen::server::Phase::Loading, p)) => {
                    format!("CARREGANDO {}", p.unwrap_or(""))
                        .trim_end()
                        .to_string()
                }
                Some((qwen::server::Phase::Up, p)) => {
                    format!("NO AR {}", p.unwrap_or("")).trim_end().to_string()
                }
            },
        ),
    };
    let open = app.tab == section;
    let marker = if open { "▾" } else { "▸" };
    // `h`/`l` andam uma seção por vez: a tecla que leva até esta é relativa à aberta
    let (at, here) = (app.pos(section), app.pos(app.tab));
    let key = match at.cmp(&here) {
        std::cmp::Ordering::Less => format!("h{}", hops(here - at)),
        _ => format!("l{}", hops(at.saturating_sub(here))),
    };
    let line = if open {
        let style = Style::default()
            .fg(Color::Black)
            .bg(th.accent)
            .add_modifier(Modifier::BOLD);
        Line::from(vec![Span::styled(
            format!(" {marker} {name}  {summary} "),
            style,
        )])
    } else {
        Line::from(vec![
            Span::styled(format!(" {marker} {name}"), th.bold(th.accent)),
            Span::styled(format!("  {summary}  "), th.muted()),
            Span::styled(format!("[{key}] abrir"), th.muted()),
        ])
    };
    f.render_widget(Paragraph::new(line), area);
}

/// "" para um passo; "×2" para dois (o rótulo vira `[l×2]`).
fn hops(n: usize) -> String {
    if n > 1 {
        format!("×{n}")
    } else {
        String::new()
    }
}

fn banner_for(app: &App) -> Option<(String, Color)> {
    if app.tab != Tab::Gpu {
        return None;
    }
    let th = app.theme();
    if app.gpu.is_none() {
        return None;
    }
    match app.daemon_status() {
        DaemonStatus::Online => None,
        DaemonStatus::ObserveOnly => Some((" DAEMON EM MODO OBSERVADOR - ações de GPU desativadas".into(), th.warn)),
        DaemonStatus::Offline => Some((
            " DAEMON OFFLINE - AUTO e troca de modo inativos (a trava de boot/minuto continua valendo)".into(),
            th.bad,
        )),
    }
}

fn draw_popup(f: &mut Frame, app: &App) {
    let th = app.theme();
    match &app.popup {
        Popup::None => {}
        Popup::Help => {
            let body = [
                "Tab / Shift-Tab   próximo / anterior painel",
                "1-4               foco direto no painel",
                "↑↓ ou j/k         mover seleção",
                "Enter / espaço    aplicar o item selecionado",
                "h / l  (← →)     seção anterior / próxima (GPU, QWEN, RENDERS)",
                "q / Ctrl-C        sair",
                "",
                "GPU:  a auto   r retomada   X desligar proteção   u undervolt   -/+ teto",
                "QWEN: i iniciar (último perfil)   x parar   d defesa   t ataque",
                "RENDERS: só leitura (jobs do re-motion; ↑↓ no histórico)",
                "",
                "Pressione qualquer tecla para fechar.",
            ]
            .iter()
            .map(|l| Line::styled(l.to_string(), th.text()))
            .collect();
            ui::popup::draw(f, &th, "Ajuda", body, false);
        }
        Popup::Confirm { title, body, .. } => ui::popup::draw(
            f,
            &th,
            title,
            body.iter()
                .map(|l| Line::styled(l.clone(), th.text()))
                .collect(),
            false,
        ),
        Popup::TypeConfirm {
            title,
            body,
            word,
            input,
            ..
        } => {
            let mut lines: Vec<Line> = body
                .iter()
                .map(|l| Line::styled(l.clone(), th.text()))
                .collect();
            lines.push(Line::from(vec![
                Span::styled(format!("Digite {word} e Enter: "), th.muted()),
                Span::styled(input.clone(), th.bold(th.bad)),
                Span::styled("▏", th.bold(th.bad)),
            ]));
            lines.push(Line::styled("Esc cancela.", th.muted()));
            ui::popup::draw(f, &th, title, lines, true);
        }
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::app::{Msg, Shared};
    use crate::gpu::state::*;
    use crate::nvidia::GpuSample;
    use crate::winpath;
    use ratatui::{Terminal, backend::TestBackend};
    use std::sync::{Arc, mpsc};

    fn dump(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        let w = buf.area.width as usize;
        buf.content()
            .chunks(w)
            .map(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn fake_app(tab: Tab, mode: &str, heartbeat_age: i64) -> App {
        let (tx, _rx) = mpsc::channel();
        let mut app = App::new(tab, tx, Arc::new(Shared::default()), true);
        for w in [34.0, 35.0, 60.0, 85.0, 40.0, 34.0] {
            app.watt_history.push_back(w);
        }
        let state = parse_state(&format!(
            r#"{{"mode":"{mode}","heartbeat":{},"mem_target":810,"auto":true,"protected":true,"resume":true,
            "health":{{"total":11,"seven_days":4,"since_text":"5d 19h","last":"2026-10-09T01:24:25"}},"tdr_alert":null,"last_result":null}}"#,
            winpath::epoch_now() - heartbeat_age
        ));
        app.on_msg(Msg::Gpu(GpuSnapshot {
            sample: Some(GpuSample {
                pstate: "P5".into(),
                core_mhz: 810,
                mem_mhz: 810,
                watts: 40.0,
                temp_c: 43,
                util_pct: 20,
                vram_used_mb: 2057,
                vram_free_mb: 7997,
            }),
            daemon: state,
            log_tail: vec![
                "2026-10-13 21:19:02 AUTO ok gpu=800-2100 mem=810-810 t=1".into(),
                "2026-10-13 21:16:18 GUI -> ECONOMIA (mem=810) ok=True".into(),
            ],
        }));
        app
    }

    #[test]
    fn renders_gpu_screen() {
        let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
        let app = fake_app(Tab::Gpu, "active", 1);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        eprintln!("{s}");
        assert!(s.contains("ECONOMIA") && s.contains("ATIVO") && s.contains("5d 19h"));
        assert!(!s.contains("OFFLINE"));
    }

    #[test]
    fn offline_daemon_shows_banner() {
        let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
        let app = fake_app(Tab::Gpu, "active", 600);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        assert!(dump(&term).contains("DAEMON OFFLINE"));
    }

    #[test]
    fn offline_daemon_blocks_gpu_actions() {
        let mut app = fake_app(Tab::Gpu, "active", 600);
        app.gpu_focus = 1;
        app.mode_sel = 1;
        app.on_key(ratatui::crossterm::event::KeyEvent::from(
            ratatui::crossterm::event::KeyCode::Enter,
        ));
        assert!(app.pending.is_none());
        assert!(app.status.0.contains("offline"));
    }

    #[test]
    fn renders_qwen_screen() {
        let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
        let mut app = fake_app(Tab::Qwen, "active", 1);
        app.on_msg(Msg::Qwen(qwen::server::QwenSnapshot {
            server: qwen::server::ServerState {
                phase: qwen::server::Phase::Down,
                active_profile: None,
                ctx: 0,
                ram_gb: 0.0,
            },
            gpu: None,
            watched: Some(qwen::server::Watched {
                scope: qwen::agent::Scope {
                    label: "TESTE".into(),
                    path: None,
                    agents: vec![("ataque".into(), "ATAQUE".into())],
                },
                active_agent: Some("ataque".into()),
                activity: Vec::new(),
                log_mtime: std::time::SystemTime::now(),
                live: None,
            }),
            saved_profile: "jailbreak".into(),
            log_tail: vec!["2026-10-13 09:30:28 GUI iniciada (tray=True)".into()],
        }));
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        eprintln!("{s}");
        assert!(s.contains("PARADO") && s.contains("JAILBREAK") && s.contains("ATIVO"));
    }

    #[test]
    fn one_tab_holds_both_sections_and_h_l_switch_the_open_one() {
        let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
        let mut app = fake_app(Tab::Gpu, "active", 1);
        term.draw(|f| draw(f, f.area(), &app, &["SISTEMAS"], &["BOTS"]))
            .unwrap();
        let s = dump(&term);
        assert!(s.contains("MODOS") && !s.contains("MODO GPU  MODO QWEN"));
        assert!(
            s.contains("▾ MODO GPU") && s.contains("▸ P-STATES") && s.contains("[l] abrir"),
            "{s}"
        );
        assert!(s.contains("ECONOMIA"), "the open section shows its screen");

        let key = |c| {
            ratatui::crossterm::event::KeyEvent::from(ratatui::crossterm::event::KeyCode::Char(c))
        };
        app.on_key(key('l'));
        assert!(app.tab == Tab::Pstates);
        app.on_key(key('l'));
        assert!(app.tab == Tab::Qwen);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(
            s.contains("▸ MODO GPU") && s.contains("▾ MODO QWEN") && s.contains("[h×2] abrir"),
            "{s}"
        );
        assert!(
            s.contains("PERFIS") || s.contains("Perfil") || s.contains("Servidor"),
            "{s}"
        );
        app.on_key(key('h'));
        app.on_key(key('h'));
        assert!(app.tab == Tab::Gpu);
    }

    #[test]
    fn pstates_section_shows_state_ladder_and_who_manages() {
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let app = fake_app(Tab::Pstates, "active", 1);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(s.contains("▾ P-STATES") && s.contains("P5"), "{s}");
        assert!(
            s.contains("Degraus") && s.contains("Quem manda") && s.contains("Trocas recentes"),
            "{s}"
        );
        assert!(s.contains("P0") && s.contains("P8"), "{s}");
        assert!(s.contains("810"), "{s}");
    }

    fn job(
        kind: &str,
        slug: &str,
        status: crate::renders::state::Status,
        phase: crate::renders::state::Phase,
        ago_start: i64,
        finished_ago: Option<i64>,
    ) -> crate::renders::state::JobView {
        use crate::renders::state::Job;
        let now = winpath::epoch_now();
        crate::renders::state::JobView {
            job: Job {
                version: 1,
                id: format!("{kind}-{slug}"),
                kind: kind.into(),
                brand: "oxid-moon".into(),
                slug: slug.into(),
                status,
                gpu: true,
                started: now - ago_start,
                updated: now,
                finished: finished_ago.map(|a| now - a),
                ..Job::default()
            },
            phase,
        }
    }

    fn renders_app(jobs: Vec<crate::renders::state::JobView>) -> App {
        let mut app = fake_app(Tab::Renders, "active", 1);
        app.on_msg(Msg::Renders(crate::renders::state::RendersSnapshot {
            jobs,
            dir_exists: true,
        }));
        app
    }

    #[test]
    fn renders_screen_shows_active_progress_eta_and_history() {
        use crate::renders::state::{Phase, Status};
        let mut running = job(
            "render",
            "gpu-vram",
            Status::Running,
            Phase::Running,
            30,
            None,
        );
        running.job.step = "render".into();
        running.job.step_n = 1;
        running.job.step_total = 3;
        running.job.progress = Some(0.25);
        let mut failed = job(
            "audio",
            "nvidia-vs-amd",
            Status::Error,
            Phase::Failed,
            400,
            Some(300),
        );
        failed.job.detail = "saiu com codigo 143".into();
        let done = job("render", "phantom", Status::Ok, Phase::Done, 900, Some(840));
        let app = renders_app(vec![running, failed, done]);
        let mut term = Terminal::new(TestBackend::new(130, 34)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        eprintln!("{s}");
        assert!(s.contains("▾ RENDERS") && s.contains("1 na GPU"), "{s}");
        assert!(
            s.contains("oxid-moon/gpu-vram") && s.contains("1/3 render") && s.contains("25%"),
            "{s}"
        );
        assert!(s.contains("faltam ~1m30s"), "{s}");
        assert!(
            s.contains("oxid-moon/nvidia-vs-amd") && s.contains("oxid-moon/phantom"),
            "{s}"
        );
        assert!(
            s.contains("saiu com codigo 143"),
            "o detalhe do job selecionado aparece no rodapé: {s}"
        );
        assert!(s.contains("GPU agora") && s.contains("VRAM"), "{s}");
    }

    #[test]
    fn renders_screen_warns_about_resident_voice_server_with_gpu_job() {
        use crate::renders::state::{Phase, Status};
        let app = renders_app(vec![
            job(
                "previa",
                "voz",
                Status::Resident,
                Phase::Resident,
                600,
                None,
            ),
            job("audio", "x", Status::Running, Phase::Running, 10, None),
        ]);
        let mut term = Terminal::new(TestBackend::new(130, 34)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(
            s.contains("voz residente") && s.contains("previa-voz.sh stop"),
            "{s}"
        );
        assert!(s.contains("não comporta"), "{s}");
    }

    #[test]
    fn renders_screen_empty_states() {
        let mut term = Terminal::new(TestBackend::new(130, 34)).unwrap();
        let mut app = fake_app(Tab::Renders, "active", 1);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        assert!(
            dump(&term).contains("lendo..."),
            "antes da primeira leitura"
        );
        app.on_msg(Msg::Renders(
            crate::renders::state::RendersSnapshot::default(),
        ));
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(
            s.contains("nenhum job registrado ainda") && s.contains("sem jobs terminados"),
            "{s}"
        );
    }

    #[test]
    fn narrow_terminal_still_draws_the_job_panels() {
        use crate::renders::state::{Phase, Status};
        let app = renders_app(vec![job(
            "render",
            "gpu-vram",
            Status::Running,
            Phase::Running,
            5,
            None,
        )]);
        let mut term = Terminal::new(TestBackend::new(70, 24)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(
            s.contains("Ativos") && s.contains("Histórico") && s.contains("oxid-moon/gpu-vram"),
            "{s}"
        );
    }

    #[test]
    fn h_and_l_walk_the_four_sections_without_wrapping() {
        let key = |c| {
            ratatui::crossterm::event::KeyEvent::from(ratatui::crossterm::event::KeyCode::Char(c))
        };
        let mut app = fake_app(Tab::Gpu, "active", 1);
        app.on_key(key('h'));
        assert!(app.tab == Tab::Gpu, "no limite esquerdo fica onde está");
        app.on_key(key('l'));
        assert!(app.tab == Tab::Pstates);
        app.on_key(key('l'));
        assert!(app.tab == Tab::Qwen);
        app.on_key(key('l'));
        assert!(app.tab == Tab::Renders);
        app.on_key(key('l'));
        assert!(app.tab == Tab::Renders, "no limite direito fica onde está");
        app.on_key(key('h'));
        assert!(app.tab == Tab::Qwen);
    }

    #[test]
    fn folded_bars_name_the_key_relative_to_the_open_section() {
        let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
        let mut app = fake_app(Tab::Gpu, "active", 1);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(s.contains("▸ RENDERS") && s.contains("[l×3] abrir"), "{s}");
        app.set_tab(Tab::Renders);
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(
            s.contains("▸ MODO GPU") && s.contains("[h×3] abrir") && s.contains("[h] abrir"),
            "{s}"
        );
    }

    fn detail_app() -> App {
        use crate::renders::state::{Phase, Status};
        let mut running = job("audio", "gta6", Status::Running, Phase::Running, 90, None);
        running.job.step = "alinhamento (whisper)".into();
        running.job.step_n = 2;
        running.job.step_total = 3;
        let done = job("render", "phantom", Status::Ok, Phase::Done, 900, Some(840));
        renders_app(vec![running, done])
    }

    #[test]
    fn enter_opens_job_detail_with_live_log_and_esc_closes_it() {
        let key = |c| ratatui::crossterm::event::KeyEvent::from(c);
        let mut app = detail_app();
        app.renders_focus = 0;
        app.on_key(key(ratatui::crossterm::event::KeyCode::Enter));
        assert_eq!(
            app.renders_detail.as_deref(),
            Some("audio-gta6"),
            "Enter no painel Ativos abre o job ativo"
        );
        assert_eq!(
            app.renders_watching().as_deref(),
            Some("audio-gta6"),
            "o worker passa a ler o log dele"
        );
        app.on_msg(Msg::RenderLog("outro-job".into(), vec!["ignorada".into()]));
        assert!(app.renders_log.is_empty(), "log de outro job é descartado");
        app.on_msg(Msg::RenderLog(
            "audio-gta6".into(),
            [
                "== etapa 1: narracao",
                "linha da voz",
                "== etapa 2: alinhamento (whisper)",
                "Traceback (most recent call last)",
            ]
            .map(String::from)
            .to_vec(),
        ));
        let mut term = Terminal::new(TestBackend::new(130, 34)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        eprintln!("{s}");
        assert!(
            s.contains("Estado")
                && s.contains("rodando")
                && s.contains("2/3 alinhamento (whisper)"),
            "{s}"
        );
        assert!(
            s.contains("Etapas") && s.contains("✓ 1. narracao") && s.contains("▶ 2. alinhamento"),
            "{s}"
        );
        assert!(
            s.contains("Saída - ao vivo") && s.contains("linha da voz") && s.contains("Traceback"),
            "{s}"
        );
        assert!(
            s.contains("esc") && s.contains("voltar"),
            "dica de teclas do detalhe: {s}"
        );
        app.on_key(key(ratatui::crossterm::event::KeyCode::Esc));
        assert!(app.renders_detail.is_none() && app.renders_log.is_empty());
        assert!(
            app.renders_watching().is_none(),
            "fechou: o worker para de ler o log"
        );
    }

    #[test]
    fn detail_shows_processes_and_frame_rate_even_without_a_log() {
        use crate::app::ProcRow;
        use ratatui::crossterm::event::{KeyCode, KeyEvent};
        let mut app = detail_app();
        app.renders_focus = 0;
        if let Some(snap) = app.renders.as_mut() {
            let v = snap
                .jobs
                .iter_mut()
                .find(|v| v.job.id == "audio-gta6")
                .unwrap();
            v.job.kind = "render".into();
            v.job.started = winpath::epoch_now() - 100;
            v.job.detail = "50/200, time remaining: 5m".into();
            v.job.progress = Some(0.25);
        }
        app.on_key(KeyEvent::from(KeyCode::Enter));
        app.on_msg(Msg::RenderProcs(
            "audio-gta6".into(),
            vec![
                ProcRow {
                    name: "chrome-headless".into(),
                    count: 6,
                    cpu_pct: 540.0,
                    rss_mb: 3000,
                },
                ProcRow {
                    name: "ffmpeg".into(),
                    count: 1,
                    cpu_pct: 35.0,
                    rss_mb: 120,
                },
            ],
        ));
        let mut term = Terminal::new(TestBackend::new(130, 34)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        eprintln!("{s}");
        assert!(
            s.contains("Processos do job")
                && s.contains("chrome-headless ×6")
                && s.contains("540% CPU")
                && s.contains("ffmpeg"),
            "{s}"
        );
        assert!(s.contains("50/200") && s.contains("0.5 por segundo"), "{s}");
        assert!(
            s.contains("sem saída registrada"),
            "sem log, o resto continua útil: {s}"
        );
    }

    #[test]
    fn detail_scrolls_back_and_follows_again_and_handles_a_vanished_job() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent};
        let mut app = detail_app();
        app.renders_focus = 1;
        app.on_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(
            app.renders_detail.as_deref(),
            Some("render-phantom"),
            "Enter no Histórico abre o job terminado"
        );
        app.on_msg(Msg::RenderLog(
            "render-phantom".into(),
            (0..30).map(|i| format!("l{i}")).collect(),
        ));
        app.on_key(KeyEvent::from(KeyCode::Up));
        app.on_key(KeyEvent::from(KeyCode::Up));
        assert_eq!(
            app.renders_scroll, 2,
            "seta para cima rola para o mais antigo"
        );
        app.on_key(KeyEvent::from(KeyCode::End));
        assert_eq!(app.renders_scroll, 0);
        app.on_key(KeyEvent::from(KeyCode::PageUp));
        assert_eq!(app.renders_scroll, 10);
        app.on_msg(Msg::Renders(
            crate::renders::state::RendersSnapshot::default(),
        ));
        let mut term = Terminal::new(TestBackend::new(130, 20)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        assert!(
            dump(&term).contains("não existe mais"),
            "job podado não derruba a tela"
        );
    }

    #[test]
    fn detail_without_log_says_so_and_narrow_layout_fits() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent};
        let mut app = detail_app();
        app.renders_focus = 0;
        app.on_key(KeyEvent::from(KeyCode::Enter));
        let mut term = Terminal::new(TestBackend::new(70, 30)).unwrap();
        term.draw(|f| draw(f, f.area(), &app, &[], &[])).unwrap();
        let s = dump(&term);
        assert!(
            s.contains("sem saída registrada") && s.contains("oxid-moon/gta6"),
            "{s}"
        );
    }

    #[test]
    fn renders_is_read_only_and_the_history_cursor_moves() {
        use crate::renders::state::{Phase, Status};
        let key = |c| {
            ratatui::crossterm::event::KeyEvent::from(ratatui::crossterm::event::KeyCode::Char(c))
        };
        let mut app = renders_app(vec![
            job("render", "a", Status::Ok, Phase::Done, 100, Some(50)),
            job("render", "b", Status::Ok, Phase::Done, 200, Some(150)),
        ]);
        assert_eq!(app.renders_sel, 0);
        app.on_key(key('j'));
        assert_eq!(app.renders_sel, 1);
        app.on_key(key('j'));
        assert_eq!(app.renders_sel, 0, "dá a volta como as outras listas");
        for c in ['a', 'r', 'X', 'i', 'x', 'd', 't'] {
            app.on_key(key(c));
        }
        app.on_key(ratatui::crossterm::event::KeyEvent::from(
            ratatui::crossterm::event::KeyCode::Enter,
        ));
        assert!(
            app.pending.is_none() && matches!(app.popup, Popup::None),
            "nenhuma ação sai da aba Renders"
        );
    }

    #[test]
    fn a_shorter_history_clamps_the_cursor() {
        use crate::renders::state::{Phase, RendersSnapshot, Status};
        let mut app = renders_app(
            (0..5)
                .map(|i| {
                    job(
                        "render",
                        &format!("s{i}"),
                        Status::Ok,
                        Phase::Done,
                        100 + i,
                        Some(50),
                    )
                })
                .collect(),
        );
        app.renders_sel = 4;
        app.on_msg(Msg::Renders(RendersSnapshot::default()));
        assert_eq!(app.renders_sel, 0);
    }
}
