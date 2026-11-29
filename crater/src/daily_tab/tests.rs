use super::*;
use crate::daily_src::Commit;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

fn press(tab: &mut DailyTab, code: KeyCode) -> Option<Cmd> {
    tab.on_key(KeyEvent::from(code))
}

fn ctx(with_commit: bool) -> Context {
    let commits = if with_commit {
        vec![Commit {
            repo: "r".into(),
            hash: "a1".into(),
            date: "2026-11-04".into(),
            subject: "feat: x".into(),
        }]
    } else {
        vec![]
    };
    Context {
        today: "2026-11-05".into(),
        since: "2026-11-04".into(),
        commits,
        ..Context::default()
    }
}

fn loaded(with_commit: bool, saved: Option<&str>) -> DailyTab {
    let mut tab = DailyTab::default();
    tab.tick();
    tab.apply(Msg::Collected {
        ctx: ctx(with_commit),
        saved: saved.map(String::from),
    });
    tab
}

fn said(tab: &DailyTab) -> &str {
    tab.status.as_ref().map_or("", |s| s.0.as_str())
}

#[test]
fn the_tab_collects_once_when_first_shown() {
    let mut tab = DailyTab::default();
    assert_eq!(tab.tick(), vec![Cmd::Collect]);
    assert!(tab.collecting());
    assert_eq!(tab.tick(), vec![], "no second collect on the next ticks");
    tab.apply(Msg::Collected {
        ctx: ctx(true),
        saved: None,
    });
    assert!(!tab.collecting() && tab.ctx.is_some());
    assert_eq!(tab.tick(), vec![]);
}

#[test]
fn today_s_saved_daily_is_shown_without_calling_the_model() {
    let tab = loaded(true, Some("**Ontem**\n- fiz X"));
    assert_eq!(tab.text.as_deref(), Some("**Ontem**\n- fiz X"));
    assert!(!tab.generating());
}

#[test]
fn collecting_again_keeps_a_daily_already_generated() {
    let mut tab = loaded(true, None);
    tab.apply(Msg::Generated(Ok(Generated {
        text: "nova".into(),
        save_error: None,
    })));
    tab.apply(Msg::Collected {
        ctx: ctx(true),
        saved: Some("velha, do disco".into()),
    });
    assert_eq!(tab.text.as_deref(), Some("nova"));
}

#[test]
fn g_generates_from_the_collected_context_only_once_at_a_time() {
    let mut tab = loaded(true, None);
    match press(&mut tab, KeyCode::Char('g')) {
        Some(Cmd::Generate(c)) => assert_eq!(c, ctx(true)),
        other => panic!("{other:?}"),
    }
    assert!(tab.generating());
    assert_eq!(press(&mut tab, KeyCode::Enter), None);
    assert!(said(&tab).contains("Já estou gerando"));
}

#[test]
fn g_waits_for_the_collect_and_refuses_an_empty_period() {
    let mut tab = DailyTab::default();
    tab.tick();
    assert_eq!(press(&mut tab, KeyCode::Char('g')), None);
    assert!(said(&tab).contains("Ainda coletando"));

    let mut tab = loaded(false, None);
    assert_eq!(press(&mut tab, KeyCode::Char('g')), None);
    assert!(said(&tab).contains("nada para resumir") && !tab.generating());
}

#[test]
fn a_new_daily_replaces_the_text_resets_the_scroll_and_reports_the_save() {
    let mut tab = loaded(true, Some("a\nb\nc"));
    press(&mut tab, KeyCode::Char('j'));
    assert_eq!(tab.scroll, 1);
    press(&mut tab, KeyCode::Char('g'));
    tab.apply(Msg::Generated(Ok(Generated {
        text: "x\ny".into(),
        save_error: None,
    })));
    assert_eq!(
        (tab.text.as_deref(), tab.scroll, tab.generating()),
        (Some("x\ny"), 0, false)
    );
    assert_eq!(
        tab.status,
        Some(("Daily gerada e salva.".to_string(), true))
    );

    tab.apply(Msg::Generated(Ok(Generated {
        text: "z".into(),
        save_error: Some("não consegui salvar a daily".into()),
    })));
    assert!(
        !tab.status.as_ref().unwrap().1
            && said(&tab).contains("Daily gerada, mas não consegui salvar"),
        "{:?}",
        tab.status
    );
    assert_eq!(
        tab.text.as_deref(),
        Some("z"),
        "the text is kept even if the file is not"
    );
}

#[test]
fn a_failed_generation_keeps_the_previous_daily_and_says_why() {
    let mut tab = loaded(true, Some("anterior"));
    press(&mut tab, KeyCode::Char('g'));
    tab.apply(Msg::Generated(Err("o claude demorou mais de 180 s".into())));
    assert!(!tab.generating());
    assert_eq!(tab.text.as_deref(), Some("anterior"));
    assert_eq!(
        tab.status,
        Some(("o claude demorou mais de 180 s".to_string(), false))
    );
}

#[test]
fn y_copies_the_text_and_r_collects_again() {
    let mut tab = loaded(true, None);
    assert_eq!(press(&mut tab, KeyCode::Char('y')), None);
    assert!(said(&tab).contains("Ainda não tem daily"));

    tab.apply(Msg::Generated(Ok(Generated {
        text: "daily pronta".into(),
        save_error: None,
    })));
    assert_eq!(
        press(&mut tab, KeyCode::Char('y')),
        Some(Cmd::Copy("daily pronta".into()))
    );
    tab.apply(Msg::Copied(Ok("wl-copy")));
    assert_eq!(
        tab.status,
        Some(("Daily copiada (wl-copy).".to_string(), true))
    );
    tab.apply(Msg::Copied(Err(
        "sem wl-copy, xclip, xsel ou clip.exe para copiar".into(),
    )));
    assert!(!tab.status.as_ref().unwrap().1);

    assert_eq!(press(&mut tab, KeyCode::Char('r')), Some(Cmd::Collect));
    assert_eq!(
        press(&mut tab, KeyCode::Char('r')),
        None,
        "already collecting"
    );
    assert!(said(&tab).contains("Já estou coletando"));
}

#[test]
fn scrolling_stays_inside_the_text() {
    let text = (0..30)
        .map(|i| format!("linha {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut tab = loaded(true, Some(&text));
    for _ in 0..5 {
        press(&mut tab, KeyCode::PageDown);
    }
    assert_eq!(tab.scroll, 29, "the last line is the furthest");
    press(&mut tab, KeyCode::PageUp);
    assert_eq!(tab.scroll, 19);
    press(&mut tab, KeyCode::Home);
    press(&mut tab, KeyCode::Char('k'));
    assert_eq!(tab.scroll, 0);

    let mut empty = loaded(true, None);
    press(&mut empty, KeyCode::Char('j'));
    assert_eq!(empty.scroll, 0, "nothing to scroll without a daily");
}

#[test]
fn a_key_clears_the_old_status() {
    let mut tab = loaded(true, None);
    tab.apply(Msg::Copied(Ok("xclip")));
    press(&mut tab, KeyCode::Char('j'));
    assert_eq!(tab.status, None);
}
