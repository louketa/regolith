use super::*;
use crate::daily_src::{Commit, Pr};
use crate::daily_tab::{Generated, Msg};
use crate::home_src::azdo::WorkItem;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn render(tab: &DailyTab, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_body(f, f.area(), tab, &Theme::GPU))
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

fn ctx() -> Context {
    Context {
        today: "2026-11-05".into(),
        since: "2026-11-04".into(),
        commits: vec![
            Commit {
                repo: "acme-front".into(),
                hash: "a1".into(),
                date: "2026-11-04".into(),
                subject: "feat: filtro por data no relatório".into(),
            },
            Commit {
                repo: "crater".into(),
                hash: "b2".into(),
                date: "2026-11-04".into(),
                subject: "feat: aba daily".into(),
            },
        ],
        changed: vec![WorkItem {
            id: 15101,
            title: "Migrar tela de login".into(),
            state: "Done".into(),
            kind: "Task".into(),
        }],
        open: vec![WorkItem {
            id: 15110,
            title: "Dashboard de migração".into(),
            state: "Active".into(),
            kind: "PBI".into(),
        }],
        prs: vec![],
        warnings: vec!["Azure DevOps: sem login no az (rode: az login)".into()],
    }
}

fn tab(text: Option<&str>) -> DailyTab {
    let mut t = DailyTab::default();
    t.tick();
    t.apply(Msg::Collected {
        ctx: ctx(),
        saved: text.map(String::from),
    });
    t
}

#[test]
fn the_left_pane_lists_what_was_collected_and_the_warnings() {
    let out = render(&tab(None), 200, 16);
    assert!(out.contains("Contexto · desde 2026-11-04"), "{out}");
    assert!(
        out.contains("Commits (2)")
            && out.contains("acme-front feat: filtro por data no relatório")
            && out.contains("crater feat: aba daily"),
        "{out}"
    );
    assert!(
        out.contains("Work items que mexi (1)") && out.contains("#15101 Done Migrar tela de login"),
        "{out}"
    );
    assert!(
        out.contains("Em aberto para mim (1)") && out.contains("#15110 Active"),
        "{out}"
    );
    assert!(
        !out.contains("Pull requests"),
        "GitHub is off by default, so no empty section:\n{out}"
    );
    assert!(out.contains("⚠ Azure DevOps: sem login no az"), "{out}");
}

#[test]
fn the_right_pane_explains_how_to_generate_and_then_shows_the_daily() {
    let out = render(&tab(None), 120, 16);
    assert!(out.contains("Aperte g para gerar"), "{out}");
    let out = render(&tab(Some("Ontem\n- migrei o login (#15101)")), 120, 16);
    assert!(
        out.contains("migrei o login (#15101)") && !out.contains("Aperte g"),
        "{out}"
    );
}

#[test]
fn titles_say_what_the_tab_is_busy_with() {
    let mut t = DailyTab::default();
    t.tick();
    let out = render(&t, 120, 8);
    assert!(
        out.contains("coletando commits e work items") && out.contains("Daily · coletando…"),
        "{out}"
    );

    let mut t = tab(None);
    t.on_key(ratatui::crossterm::event::KeyEvent::from(
        ratatui::crossterm::event::KeyCode::Char('g'),
    ));
    assert!(render(&t, 120, 8).contains("Daily · gerando com o claude…"));
    t.apply(Msg::Generated(Ok(Generated {
        text: "ok".into(),
        save_error: None,
    })));
    assert!(!render(&t, 120, 8).contains("gerando"));
}

#[test]
fn a_long_daily_wraps_and_scrolls() {
    let text = (0..40)
        .map(|i| format!("linha {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut t = tab(Some(&text));
    assert!(render(&t, 120, 10).contains("linha 0") && !render(&t, 120, 10).contains("linha 20"));
    for _ in 0..3 {
        t.on_key(ratatui::crossterm::event::KeyEvent::from(
            ratatui::crossterm::event::KeyCode::PageDown,
        ));
    }
    let out = render(&t, 120, 10);
    assert!(
        out.contains("linha 30") && !out.contains("linha 0\n"),
        "{out}"
    );
}

#[test]
fn github_prs_get_their_own_section_when_present() {
    let mut c = ctx();
    c.prs = vec![Pr {
        repo: "o/r".into(),
        title: "Ajusta relatório".into(),
        state: "open".into(),
        url: "u".into(),
    }];
    let lines = context_lines(&c, 60, 30, &Theme::GPU);
    let all: String = lines
        .iter()
        .map(|l| l.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("Pull requests (1)") && all.contains("o/r open Ajusta relatório"),
        "{all}"
    );
    assert_eq!(
        summary(&c),
        "2 commit(s) · 1 work item(ns) mexido(s) · 1 em aberto · 1 PR(s)"
    );
}

#[test]
fn a_long_section_is_cut_so_the_ones_below_stay_visible() {
    let mut c = ctx();
    c.commits = (0..27)
        .map(|i| Commit {
            repo: "acme-front".into(),
            hash: format!("h{i}"),
            date: "2026-11-04".into(),
            subject: format!("commit número {i}"),
        })
        .collect();
    c.open = (0..29)
        .map(|i| WorkItem {
            id: 15000 + i,
            title: format!("item aberto {i}"),
            state: "Active".into(),
            kind: "Task".into(),
        })
        .collect();
    let mut t = DailyTab::default();
    t.tick();
    t.apply(Msg::Collected {
        ctx: c,
        saved: None,
    });
    let out = render(&t, 200, 24);
    assert!(
        out.contains("Commits (27)") && out.contains("commit número 0"),
        "{out}"
    );
    assert!(
        !out.contains("commit número 26"),
        "the tail of a long section is cut:\n{out}"
    );
    assert!(out.contains("… +"), "and says how many are left:\n{out}");
    assert!(
        out.contains("Work items que mexi (1)")
            && out.contains("Em aberto para mim (29)")
            && out.contains("item aberto 0"),
        "{out}"
    );
    assert!(
        out.contains("⚠ Azure DevOps"),
        "warnings are never pushed out:\n{out}"
    );

    // a short list is shown whole, and its unused rows go to the next section
    let out = render(&tab(None), 200, 24);
    assert!(!out.contains("… +"), "{out}");
}
