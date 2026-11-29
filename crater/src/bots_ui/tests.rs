use super::*;
use crate::bots_tab::{Bot, JobDetail, JobRow, Msg, Project, Snapshot, Worker};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde_json::json;

fn render(tab: &BotsTab) -> String {
    let mut term = Terminal::new(TestBackend::new(90, 12)).unwrap();
    term.draw(|f| draw_body(f, f.area(), tab, &Theme::GPU, 1_000_000, true))
        .unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn tab() -> BotsTab {
    let mut t = BotsTab::new(None);
    t.tick();
    let bot = |id, name: &str, kind: &str, enabled, pending| Bot {
        id,
        project_id: 1,
        name: name.into(),
        kind: kind.into(),
        enabled,
        pending,
    };
    t.apply(Msg::Snapshot {
        jobs_of: None,
        result: Ok(Snapshot {
            projects: vec![Project {
                id: 1,
                name: "Lojinha".into(),
                bots_count: 2,
            }],
            bots: vec![
                bot(10, "Eco", "echo", true, 2),
                bot(11, "Canal", "telegram", false, 0),
            ],
            worker: Some(Worker {
                id: Some("pc".into()),
                heartbeat_at: 1_000_000 - 20,
            }),
            jobs: vec![JobRow {
                id: 42,
                kind: "echo.test".into(),
                status: "failed".into(),
                created_at: Some("1970-01-12T13:46:00Z".into()),
                error: Some("boom".into()),
            }],
        }),
    });
    t
}

#[test]
fn renders_each_level() {
    let mut t = tab();
    let projects = render(&t);
    assert!(
        projects.contains("Projetos")
            && projects.contains("Lojinha")
            && projects.contains("2 bots · 1 ligados"),
        "{projects}"
    );
    t.on_key(KeyEvent::from(KeyCode::Enter));
    let bots = render(&t);
    assert!(
        bots.contains("Bots de Lojinha")
            && bots.contains("Eco")
            && bots.contains("ligado")
            && bots.contains("desligado")
            && bots.contains("2 pendentes"),
        "{bots}"
    );
    t.on_key(KeyEvent::from(KeyCode::Char('J')));
    t.tick();
    let snap = Snapshot {
        projects: t.projects.clone(),
        bots: t.bots.clone(),
        jobs: vec![JobRow {
            id: 42,
            kind: "echo.test".into(),
            status: "failed".into(),
            created_at: None,
            error: Some("boom".into()),
        }],
        ..Snapshot::default()
    };
    t.apply(Msg::Snapshot {
        jobs_of: Some(10),
        result: Ok(snap),
    });
    let jobs = render(&t);
    assert!(
        jobs.contains("Jobs de Eco")
            && jobs.contains("#42")
            && jobs.contains("failed")
            && jobs.contains("boom"),
        "{jobs}"
    );
    t.on_key(KeyEvent::from(KeyCode::Enter));
    t.apply(Msg::Detail(Ok(JobDetail {
        row: JobRow {
            id: 42,
            kind: "echo.test".into(),
            status: "failed".into(),
            created_at: None,
            error: Some("boom".into()),
        },
        attempts: 3,
        worker_id: Some("pc".into()),
        payload: json!({"msg": "oi"}),
        result: json!(null),
        log_tail: vec!["linha um".into(), "linha dois".into()],
    })));
    let detail = render(&t);
    assert!(
        detail.contains("payload: {\"msg\":\"oi\"}")
            && detail.contains("linha dois")
            && detail.contains("erro: boom"),
        "{detail}"
    );
    println!("{projects}\n\n{bots}\n\n{jobs}\n\n{detail}");
}

#[test]
fn renders_setup_instructions() {
    let (mut t, _) = crate::bots_tab::init(std::path::Path::new("/nonexistent/bots.toml"));
    t.on_key(KeyEvent::from(KeyCode::Enter));
    let out = render(&t);
    assert!(
        out.contains("Config não encontrada") && out.contains("bots-login"),
        "{out}"
    );
}

#[test]
fn header_shows_environment_host_and_switch_hint() {
    let mut t = tab();
    t.env_name = "prod".into();
    t.host = "bots.example.com".into();
    t.can_switch = true;
    let line = |l: Line| {
        l.spans
            .iter()
            .map(|s| s.content.to_string())
            .collect::<String>()
    };
    let head = line(header(&t, 1_000_000, &Theme::GPU));
    assert!(
        head.contains("ambiente: prod · bots.example.com") && head.contains("worker online"),
        "{head}"
    );
    assert!(line(hints(&t, &Theme::GPU)).contains("ambiente"));
    t.can_switch = false;
    assert!(!line(hints(&t, &Theme::GPU)).contains("ambiente"));
}

#[test]
fn the_panel_border_follows_the_focus() {
    let corner = |focused: bool| {
        let mut term = Terminal::new(TestBackend::new(60, 8)).unwrap();
        term.draw(|f| draw_body(f, f.area(), &tab(), &Theme::GPU, 1_000_000, focused))
            .unwrap();
        term.backend().buffer().clone()[(0, 0)].style().fg
    };
    assert_eq!(corner(true), Some(Theme::GPU.accent));
    assert_eq!(corner(false), Theme::GPU.muted().fg);
}

fn line_text(l: &Line) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn the_footer_asks_for_confirmation_first_and_otherwise_shows_the_keys() {
    let mut t = tab();
    let hints = line_text(&footer(&t, &Theme::GPU));
    assert!(hints.contains("j/k") && hints.contains("Tab"), "{hints}");
    t.confirm = Some(7);
    assert!(line_text(&footer(&t, &Theme::GPU)).contains("Cancelar o job #7"));
}

#[test]
fn the_first_row_of_the_first_level_is_the_top_and_nothing_else_is() {
    let mut t = tab();
    assert!(t.at_top());
    t.sel_project = 1;
    assert!(!t.at_top());
    t.sel_project = 0;
    t.level = Level::Bots;
    assert!(!t.at_top());
}

#[test]
fn the_refresh_runs_on_the_given_cadence() {
    use std::time::Duration;
    let mut t = tab(); // the helper already did its first fetch and applied the answer
    assert!(
        t.tick_with(Duration::from_secs(30)).is_none(),
        "just fetched: too soon for a 30 s cadence"
    );
    assert!(
        t.tick_with(Duration::ZERO).is_some(),
        "a zero cadence refreshes at once"
    );
}

#[test]
fn error_card_hides_the_message_until_expanded() {
    let (mut t, _) = crate::bots_tab::init(std::path::Path::new("/nonexistent/bots.toml"));
    assert!(t.setup_error);
    let out = render(&t);
    assert!(
        out.contains("█  █  ███  █  █")
            && out.contains("exibir mensagem original")
            && !out.contains("Config não encontrada"),
        "{out}"
    );
    t.on_key(KeyEvent::from(KeyCode::Enter));
    let out = render(&t);
    assert!(
        out.contains("Config não encontrada") && out.contains("ocultar mensagem original"),
        "{out}"
    );
    let mut help = tab();
    help.setup = Some(vec!["rode hub bots-login".into()]);
    assert!(!render(&help).contains("███") && render(&help).contains("bots-login"));
}
