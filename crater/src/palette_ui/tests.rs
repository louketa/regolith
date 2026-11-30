use super::*;
use crate::palette::{Catalog, Entry, Query, entries};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

fn palette(query: &str) -> Palette {
    let systems = vec![("acme".to_string(), "Acme — Backend".to_string())];
    let mut p = Palette::new(entries(&Catalog {
        systems: &systems,
        ssh: &[],
        tabs: &[],
        panels: &[],
        groups: &[],
    }));
    for c in query.chars() {
        p.on_key(KeyEvent::from(KeyCode::Char(c)));
    }
    p
}

fn render(p: &Palette, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw(f, p, &Theme::GPU)).unwrap();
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

#[test]
fn an_empty_search_shows_the_prompt_the_first_entries_and_how_many_there_are() {
    let p = palette("");
    let out = render(&p, 100, 30);
    assert!(
        out.contains("Buscar") && out.contains("buscar telas, ferramentas, sistemas"),
        "{out}"
    );
    assert!(
        out.contains("▸ Início") && out.contains("Ir para") && out.contains("WTF · dashboard"),
        "{out}"
    );
    assert!(
        out.contains(&format!("{}/{}", p.entries.len(), p.entries.len())),
        "{out}"
    );
    assert!(
        out.contains("↑↓ mover") && out.contains("⏎ abrir") && out.contains("Esc fechar"),
        "{out}"
    );
}

#[test]
fn the_query_shows_the_best_hit_marked_with_its_key() {
    let p = palette("lazyg");
    let out = render(&p, 100, 30);
    assert!(out.contains("/ lazyg"), "{out}");
    assert!(
        out.contains("▸ Lazygit") && out.contains("Ferramenta") && out.contains("g"),
        "{out}"
    );
    assert!(
        !out.contains("Lazydocker") && !out.contains("buscar telas, ferramentas, sistemas"),
        "{out}"
    );
    assert!(out.contains(&format!("1/{}", p.entries.len())), "{out}");
}

#[test]
fn no_hit_says_so_with_the_query() {
    let out = render(&palette("zzzzqq"), 100, 30);
    assert!(
        out.contains("nada encontrado para “zzzzqq”") && out.contains(&format!("0/")),
        "{out}"
    );
}

#[test]
fn the_selection_stays_visible_when_the_list_is_longer_than_the_popup() {
    let mut p = palette("");
    for _ in 0..20 {
        p.on_key(KeyEvent::from(KeyCode::Down));
    }
    let selected = p.current().unwrap().label.clone();
    let out = render(&p, 100, 30);
    assert!(out.contains(&format!("▸ {selected}")), "{selected}\n{out}");
    assert!(!out.contains("▸ Início"), "{out}");
}

#[test]
fn it_fits_a_tiny_terminal_without_panicking() {
    for (w, h) in [(30, 8), (24, 6), (80, 5), (10, 3), (1, 1)] {
        let _ = render(&palette("sis"), w, h);
        let _ = render(&palette(""), w, h);
    }
    let out = render(&palette("sis"), 40, 10);
    assert!(out.contains("Sistemas"), "{out}");
}

#[test]
fn systems_show_their_project_and_name() {
    let out = render(&palette("backend"), 100, 30);
    assert!(
        out.contains("▸ acme · Acme — Backend") && out.contains("Sistema"),
        "{out}"
    );
}

#[test]
fn a_wtf_panel_shows_with_its_group() {
    let panels = vec![crate::palette::PanelInfo {
        page: 0,
        index: 1,
        page_name: String::new(),
        title: "Clima".into(),
        aliases: "tempo".into(),
    }];
    let mut p = Palette::new(entries(&Catalog {
        systems: &[],
        ssh: &[],
        tabs: &[],
        panels: &panels,
        groups: &[],
    }));
    for c in "clima".chars() {
        p.on_key(KeyEvent::from(KeyCode::Char(c)));
    }
    let out = render(&p, 100, 30);
    assert!(
        out.contains("▸ WTF · Clima") && out.contains("WTF"),
        "{out}"
    );
}

const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn answered(query: &str, q: Query, result: Result<Vec<Entry>, String>) -> Palette {
    let mut p = palette(query);
    p.take_due(std::time::Instant::now() + std::time::Duration::from_secs(5));
    p.apply_remote(q, result);
    p
}

fn work_item(id: u64, title: &str, state: &str) -> Entry {
    Entry::remote(
        format!("#{id} {title}"),
        state.into(),
        String::new(),
        format!("https://x/{id}"),
        format!("AB#{id}"),
    )
}

#[test]
fn the_search_shows_the_hub_s_loading_line_not_a_made_up_one() {
    let out = render(&palette("AB#"), 100, 30);
    assert!(out.contains("carregando…"), "{out}");
    assert!(
        SPINNER_FRAMES.iter().any(|f| out.contains(f)),
        "the same braille spinner as the WTF panels:\n{out}"
    );
    assert!(!out.contains("buscando"), "{out}");
    assert!(
        !out.contains("Início"),
        "the commands are not listed while a remote query is up:\n{out}"
    );
    assert!(out.contains("/ AB#"), "{out}");
    let out = render(&palette("@"), 100, 30);
    assert!(out.contains("carregando…"), "{out}");
}

#[test]
fn an_answer_lists_work_items_with_their_state_and_the_keys_for_them() {
    let p = answered(
        "AB#",
        Query::Mine,
        Ok(vec![
            work_item(15103, "Migrar tela de login", "In Progress"),
            work_item(15110, "Dashboard", "New"),
        ]),
    );
    let out = render(&p, 100, 30);
    assert!(
        out.contains("▸ #15103 Migrar tela de login") && out.contains("In Progress"),
        "{out}"
    );
    assert!(
        out.contains("  #15110 Dashboard") && out.contains("New"),
        "{out}"
    );
    assert!(!out.contains("carregando"), "{out}");
    assert!(
        out.contains("2/2") && out.contains("Ctrl+Y copiar") && out.contains("⏎ abrir"),
        "{out}"
    );
}

#[test]
fn a_long_state_is_cut_to_its_column() {
    let p = answered(
        "AB#",
        Query::Mine,
        Ok(vec![work_item(
            1,
            "Algo",
            "Homologation Approved By Client",
        )]),
    );
    let out = render(&p, 100, 30);
    assert!(
        out.contains("Homologatio…") && !out.contains("Approved"),
        "{out}"
    );
}

#[test]
fn a_failure_is_shown_in_place_of_the_list() {
    let p = answered(
        "AB#",
        Query::Mine,
        Err("sessão do az expirada (rode: az login)".into()),
    );
    let out = render(&p, 100, 30);
    assert!(
        out.contains("sessão do az expirada (rode: az login)"),
        "{out}"
    );
    assert!(
        !out.contains("carregando") && !out.contains("nada encontrado"),
        "{out}"
    );
}

#[test]
fn an_empty_answer_says_so() {
    let out = render(&answered("AB#7", Query::Id(7), Ok(vec![])), 100, 30);
    assert!(out.contains("nada encontrado"), "{out}");
    assert!(!out.contains("carregando"), "{out}");
}

#[test]
fn the_copy_note_replaces_the_count_in_the_footer() {
    let mut p = answered(
        "AB#",
        Query::Mine,
        Ok(vec![work_item(15103, "Login", "Active")]),
    );
    p.note = Some(("Copiado: AB#15103".into(), true));
    let out = render(&p, 100, 30);
    assert!(
        out.contains("Copiado: AB#15103") && !out.contains("1/1"),
        "{out}"
    );
    p.note = Some((
        "sem wl-copy, xclip, xsel ou clip.exe para copiar".into(),
        false,
    ));
    assert!(render(&p, 100, 30).contains("sem wl-copy"));
}

#[test]
fn the_empty_prompt_teaches_both_prefixes() {
    let out = render(&palette(""), 100, 30);
    assert!(
        out.contains("AB# tarefas") && out.contains("@ PRs"),
        "{out}"
    );
}

#[test]
fn commands_keep_their_own_footer_without_the_copy_key() {
    let out = render(&palette("sis"), 100, 30);
    assert!(
        out.contains("Esc fechar") && !out.contains("Ctrl+Y"),
        "{out}"
    );
}

#[test]
fn the_remote_views_fit_a_tiny_terminal() {
    for (w, h) in [(30, 8), (24, 6), (10, 3), (1, 1)] {
        let _ = render(&palette("AB#"), w, h);
        let _ = render(&answered("@", Query::Prs, Err("x".into())), w, h);
        let _ = render(
            &answered(
                "AB#",
                Query::Mine,
                Ok(vec![work_item(1, "Tarefa bem comprida para caber", "New")]),
            ),
            w,
            h,
        );
    }
}
