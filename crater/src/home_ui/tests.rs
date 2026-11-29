use super::*;
use crate::home_cfg::Config;
use crate::home_src::{Mem, Notes, Story};
use crate::home_tab::{Msg, ResData};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

// Thursday 2026-10-29 15:04:05 UTC; the local zone may shift the day by one, so day assertions stay loose where needed
const NOW: i64 = 1_793_286_245;

fn tab() -> HomeTab {
    HomeTab::new(Config::two_pages(), None)
}

fn draw_buf(tab: &HomeTab, w: u16, h: u16) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_body(f, f.area(), tab, &Theme::GPU, NOW))
        .unwrap();
    term.backend().buffer().clone()
}

fn text(buf: &Buffer) -> String {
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

fn render(tab: &HomeTab, w: u16, h: u16) -> String {
    text(&draw_buf(tab, w, h))
}

fn story(id: u64, title: &str) -> Option<Story> {
    Some(Story {
        id,
        title: title.into(),
        score: 120,
        by: "u".into(),
        comments: 33,
        url: None,
    })
}

#[test]
fn grid_gives_fixed_rows_their_height_and_splits_the_rest() {
    let t = tab();
    let page = &t.cfg.pages[0];
    let area = Rect::new(0, 0, 90, 50);
    let cal = cell_rect(area, &page.grid, &page.panels[0]);
    assert_eq!((cal.x, cal.y, cal.width, cal.height), (0, 0, 30, 10));
    let weather = cell_rect(area, &page.grid, &page.panels[1]);
    assert_eq!((weather.x, weather.width), (30, 30));
    // rows 1..=4 share the remaining 40 lines (10 each); hacker news is row 2, two columns wide
    let hn = cell_rect(area, &page.grid, &page.panels[5]);
    assert_eq!((hn.x, hn.y, hn.width, hn.height), (30, 20, 60, 10));
    let system = cell_rect(area, &page.grid, &page.panels[8]);
    assert_eq!(
        (system.x, system.y, system.width, system.height),
        (60, 40, 30, 10)
    );
}

#[test]
fn loading_panels_show_numbered_titles_and_a_spinner() {
    let s = render(&tab(), 90, 50);
    assert!(
        s.contains("Calendário 1")
            && s.contains("Clima 2")
            && s.contains("Hacker News 6")
            && s.contains("Sistema 9"),
        "{s}"
    );
    assert!(s.contains("carregando…"), "{s}");
}

#[test]
fn calendar_marks_today_with_the_accent_background() {
    let buf = draw_buf(&tab(), 90, 50);
    let today = home_src::local(NOW);
    let th = Theme::GPU;
    let marked: Vec<String> = (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .filter(|(x, y)| buf[(*x, *y)].style().bg == Some(th.selected_bg) && *y > 0 && *y < 10)
        .map(|(x, y)| buf[(x, y)].symbol().to_string())
        .collect();
    assert_eq!(marked.concat().trim(), today.day.to_string(), "{marked:?}");
    let s = text(&buf);
    assert!(
        s.contains("Seg Ter Qua Qui Sex Sáb Dom")
            && s.contains(&format!(
                "{} {}",
                home_src::MONTHS[today.month as usize - 1],
                today.year
            )),
        "{s}"
    );
}

#[test]
fn weather_system_and_resources_render_their_data() {
    let mut t = tab();
    t.apply(Msg::Weather(
        1,
        crate::home_src::parse_weather(crate::home_src::testutil::WTTR_ANSI)
            .map_err(|e| e.to_string()),
    ));
    t.apply(Msg::System(
        8,
        Ok(crate::home_tab::SysData {
            uptime: Some(90061),
            load: Some((3.05, 2.32, 2.11)),
        }),
    ));
    t.apply(Msg::Site(
        8,
        UrlState::Up {
            status: 200,
            ms: 42,
        },
    ));
    let s = render(&t, 150, 50);
    assert!(
        s.contains("Chuva moderada") && s.contains("+19(20) °C") && s.contains("(___(__)"),
        "{s}"
    );
    assert!(
        s.contains("UTC      15:04:05") && s.contains("1d 1h 1m") && s.contains("3.05 2.32 2.11"),
        "{s}"
    );
    assert!(s.contains("example.com ● no ar (42 ms)"), "{s}");
    t.apply(Msg::Site(
        8,
        UrlState::Down("rede intercepta o certificado".into()),
    ));
    assert!(render(&t, 210, 50).contains("○ fora do ar (rede intercepta o certificado)"));
}

#[test]
fn resources_show_bars_and_notes_wrap_and_scroll() {
    let mut t = tab();
    t.on_key(KeyEvent::from(KeyCode::Char('n')));
    let mem = Mem {
        total_kb: 16_000_000,
        available_kb: 8_000_000,
        swap_total_kb: 0,
        swap_free_kb: 0,
    };
    t.apply(Msg::Resources(
        10,
        Ok(ResData::for_tests(Some(42.0), Some(mem))),
    ));
    let long = "palavra ".repeat(20);
    t.apply(Msg::Notes(
        11,
        Ok(Some(Notes {
            text: format!("# Notas\n{long}\nultima linha\n"),
            mtime: None,
        })),
    ));
    let s = render(&t, 90, 12);
    assert!(
        s.contains("CPU")
            && s.contains(" 42%")
            && s.contains("Mem")
            && s.contains(" 50%")
            && s.contains("█"),
        "{s}"
    );
    assert!(!s.contains("Swap"), "no swap, no row: {s}");
    assert!(
        s.contains("# Notas") && s.matches("palavra").count() > 4,
        "wrapped over several rows: {s}"
    );
    // focus the notes and scroll past the title line
    t.on_key(KeyEvent::from(KeyCode::Char('3')));
    t.on_key(KeyEvent::from(KeyCode::Char('j')));
    assert!(!render(&t, 90, 12).contains("# Notas"));
}

#[test]
fn errors_are_short_red_text_without_the_404_art() {
    let mut t = tab();
    t.apply(Msg::HackerNews(
        5,
        Err("rede intercepta o certificado".into()),
    ));
    let buf = draw_buf(&t, 90, 50);
    let s = text(&buf);
    assert!(
        s.contains("rede intercepta o certificado") && !s.contains("█  █  ███"),
        "{s}"
    );
    let (x, y) = (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .find(|(x, y)| buf[(*x, *y)].symbol() == "r" && *y >= 21 && *x >= 31)
        .unwrap();
    assert_eq!(buf[(x, y)].style().fg, Some(Theme::GPU.bad));
}

#[test]
fn hacker_news_lists_stories_marks_the_selection_and_keeps_empty_slots() {
    let mut t = tab();
    t.apply(Msg::HackerNews(
        5,
        Ok(vec![
            story(1, "Rust 2.0 sai"),
            None,
            story(3, "Outra coisa"),
        ]),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('6')));
    t.on_key(KeyEvent::from(KeyCode::Char('j')));
    let buf = draw_buf(&t, 90, 50);
    let s = text(&buf);
    assert!(
        s.contains("  1. Rust 2.0 sai")
            && s.contains("120▲ 33c")
            && s.contains("  2. —")
            && s.contains("  3. Outra coisa"),
        "{s}"
    );
    // the selected row (index 1, the empty slot) carries the selection background
    let y = (0..buf.area.height)
        .find(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, *y)].symbol().to_string())
                .collect::<String>()
                .contains("  2. —")
        })
        .unwrap();
    assert_eq!(
        buf[(40, y)].style().bg,
        Some(Theme::GPU.selected().bg.unwrap())
    );
}

#[test]
fn focus_dims_the_other_panels_and_a_tiny_area_does_not_panic() {
    let t = tab();
    let buf = draw_buf(&t, 90, 50);
    let th = Theme::GPU;
    assert_eq!(
        buf[(0, 0)].style().fg,
        Some(th.accent),
        "panel 1 is focused"
    );
    assert_eq!(buf[(30, 0)].style().fg, th.muted().fg, "panel 2 is dimmed");
    render(&t, 10, 3);
    render(&t, 1, 1);
}

use crate::home_src::azdo::{AzColor, AzData, AzPart, AzRow};
use crate::home_src::feed::FeedItem;
use crate::home_src::github::{PullRequest, RepoBody, RepoReport};
use crate::home_src::ipinfo::{IpDetails, Trace};
use std::time::Instant;

// flat panel ids of the default layout (see home_tab tests)
const GH1: usize = 2;
const FEED: usize = 3;
const AZ: usize = 6;
const IP: usize = 7;
const URL: usize = 9;

fn pr(n: u64, title: &str) -> PullRequest {
    PullRequest {
        number: n,
        title: title.into(),
        author: "ana".into(),
        url: format!("https://github.com/a/one/pull/{n}"),
    }
}

fn report(name: &str, reviews: Vec<PullRequest>, mine: Vec<PullRequest>) -> RepoReport {
    RepoReport {
        name: name.into(),
        url: format!("https://github.com/{name}"),
        body: Ok(RepoBody {
            stars: 7,
            open_prs: 3,
            prs_capped: false,
            open_issues: 2,
            review_requests: reviews,
            my_prs: mine,
        }),
    }
}

/// Taller terminal, so a panel has room for the optional lines.
fn tall(tab: &HomeTab) -> (Buffer, String) {
    let buf = draw_buf(tab, 150, 80);
    let s = text(&buf);
    (buf, s)
}

/// Wide terminal: three 50-column columns, rows of 10 lines under the 10-line first row.
fn wide(tab: &HomeTab) -> (Buffer, String) {
    let buf = draw_buf(tab, 150, 50);
    let s = text(&buf);
    (buf, s)
}

fn find(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
    (0..buf.area.height).find_map(|y| {
        let row: Vec<String> = (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol().to_string())
            .collect();
        let line = row.concat();
        // `find` is a byte offset; the symbols are one char per cell here, so count chars
        line.find(needle)
            .map(|b| (line[..b].chars().count() as u16, y))
    })
}

#[test]
fn titles_are_numbered_in_config_order_and_page_two_starts_again_at_one() {
    let mut t = tab();
    let (_, s) = wide(&t);
    for title in [
        "Calendário 1",
        "Clima 2",
        "Meus projetos 3",
        "Notícias 4",
        "Ferramentas 5",
        "Hacker News 6",
        "Azure DevOps 7",
        "IPInfo 8",
        "Sistema 9",
    ] {
        assert!(s.contains(title), "{title}: {s}");
    }
    t.on_key(KeyEvent::from(KeyCode::Char('n')));
    let (_, s) = wide(&t);
    assert!(
        s.contains("Serviços no ar 1") && s.contains("Recursos 2") && s.contains("Notas 3"),
        "{s}"
    );
}

#[test]
fn github_shows_stats_both_lists_none_and_the_repo_in_the_title() {
    let mut t = tab();
    t.apply(Msg::Github(
        GH1,
        Ok(vec![
            report("a/one", vec![pr(11, "fix bug")], vec![]),
            report("a/two", vec![], vec![pr(5, "mine")]),
        ]),
    ));
    let (_, s) = wide(&t);
    assert!(s.contains("Meus projetos 3 · one (1/2)"), "{s}");
    assert!(s.contains("PRs 3  Issues 2  Stars 7"), "{s}");
    assert!(
        s.contains("Open Review Requests")
            && s.contains("#11")
            && s.contains("fix bug")
            && s.contains("ana"),
        "{s}"
    );
    assert!(
        s.contains("My Pull Requests") && s.contains("none"),
        "empty list says none: {s}"
    );
    t.on_key(KeyEvent::from(KeyCode::Char('3')));
    t.on_key(KeyEvent::from(KeyCode::Char('l')));
    let (_, s) = wide(&t);
    assert!(
        s.contains("two (2/2)") && s.contains("#5") && s.contains("mine"),
        "{s}"
    );
}

#[test]
fn github_warns_when_prs_are_capped_marks_the_selection_and_shows_errors_in_red() {
    let mut t = tab();
    let mut r = report("a/one", vec![pr(11, "fix bug")], vec![pr(12, "feat")]);
    if let Ok(b) = r.body.as_mut() {
        b.prs_capped = true;
    }
    t.apply(Msg::Github(
        GH1,
        Ok(vec![r, report("a/bad", vec![], vec![])]),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('3')));
    t.on_key(KeyEvent::from(KeyCode::Char('j')));
    let (buf, s) = tall(&t);
    assert!(
        s.contains("PRs 3+") && s.contains("só os 100 primeiros"),
        "{s}"
    );
    let (x, y) = find(&buf, "feat").unwrap();
    assert_eq!(
        buf[(x, y)].style().bg,
        Some(Theme::GPU.selected_bg),
        "second PR selected"
    );
    let (x, y) = find(&buf, "fix bug").unwrap();
    assert_ne!(buf[(x, y)].style().bg, Some(Theme::GPU.selected_bg));
    // an error of one repo is red text, the others stay reachable
    t.on_key(KeyEvent::from(KeyCode::Char('l')));
    let mut bad = report("a/bad", vec![], vec![]);
    bad.body = Err("repositório não encontrado (ou sem acesso)".into());
    t.apply(Msg::Github(
        GH1,
        Ok(vec![report("a/one", vec![], vec![]), bad]),
    ));
    let (buf, s) = tall(&t);
    assert!(s.contains("repositório não encontrado"), "{s}");
    let (x, y) = find(&buf, "repositório").unwrap();
    assert_eq!(buf[(x, y)].style().fg, Some(Theme::GPU.bad));
}

fn az_part(text: &str, color: Option<AzColor>, bold: bool) -> AzPart {
    AzPart {
        text: text.into(),
        color,
        bold,
    }
}

#[test]
fn azure_draws_the_header_and_rows_with_theme_colors_and_selection() {
    let mut t = tab();
    let row = |id: &str, color, bold| AzRow {
        parts: vec![
            az_part(id, Some(color), false),
            az_part("Blocked ", Some(AzColor::Red), bold),
            az_part("Quebra no login", None, false),
        ],
        url: "u".into(),
    };
    t.apply(Msg::AzDo(
        AZ,
        Ok(AzData {
            header: "acme / portal · 2 itens abertos".into(),
            rows: vec![
                row("#101 ", AzColor::Green, true),
                row("#102 ", AzColor::Blue, false),
            ],
        }),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('7')));
    let (buf, s) = wide(&t);
    let th = Theme::GPU;
    assert!(
        s.contains("acme / portal · 2 itens abertos")
            && s.contains("#101")
            && s.contains("Quebra no login"),
        "{s}"
    );
    let at = |needle: &str| {
        let (x, y) = find(&buf, needle).unwrap();
        buf[(x, y)].style()
    };
    assert_eq!(at("#101").fg, Some(th.ok));
    assert_eq!(at("#102").fg, Some(th.accent));
    assert!(
        at("Blocked").add_modifier.contains(Modifier::BOLD)
            || at("Blocked").sub_modifier.is_empty()
    );
    assert_eq!(
        at("Quebra no login").bg,
        Some(th.selected_bg),
        "first row is selected while focused"
    );
}

#[test]
fn azure_colors_map_to_the_theme_palette() {
    let th = Theme::GPU;
    let fg = |c| az_style(c, false, &th).fg;
    assert_eq!(
        (
            fg(Some(AzColor::Red)),
            fg(Some(AzColor::Green)),
            fg(Some(AzColor::Yellow))
        ),
        (Some(th.bad), Some(th.ok), Some(th.warn))
    );
    assert_eq!(
        (
            fg(Some(AzColor::Blue)),
            fg(Some(AzColor::Fuchsia)),
            fg(Some(AzColor::Gray)),
            fg(None)
        ),
        (
            Some(th.accent),
            Some(th.accent2),
            Some(th.muted),
            Some(th.text)
        )
    );
    assert!(
        az_style(Some(AzColor::Red), true, &th)
            .add_modifier
            .contains(Modifier::BOLD)
    );
}

fn page(src: &str, titles: &[&str]) -> crate::home_src::feed::FeedPage {
    crate::home_src::feed::FeedPage {
        source: src.into(),
        items: Ok(titles
            .iter()
            .map(|t| FeedItem {
                source: src.into(),
                title: (*t).into(),
                link: "https://x".into(),
            })
            .collect()),
    }
}

#[test]
fn feed_shows_one_portal_per_page_with_name_and_position() {
    let mut t = tab();
    t.apply(Msg::Feed(
        FEED,
        Ok(vec![
            page("g1", &["Primeira notícia", "Segunda notícia"]),
            page("tecnoblog", &["Terceira do blog"]),
        ]),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('4')));
    t.on_key(KeyEvent::from(KeyCode::Char('j')));
    let (buf, s) = wide(&t);
    assert!(
        s.contains("g1 (1/2)") && s.contains("Primeira notícia") && !s.contains("Terceira"),
        "{s}"
    );
    let (x, y) = find(&buf, "Segunda").unwrap();
    assert_eq!(buf[(x, y)].style().bg, Some(Theme::GPU.selected_bg));
    t.on_key(KeyEvent::from(KeyCode::Char('l')));
    let (_, s) = wide(&t);
    assert!(
        s.contains("tecnoblog (2/2)") && s.contains("Terceira do blog") && !s.contains("Primeira"),
        "{s}"
    );
}

#[test]
fn a_refresh_with_fewer_portals_keeps_the_panel_on_a_valid_page() {
    let mut t = tab();
    t.apply(Msg::Feed(
        FEED,
        Ok(vec![
            page("g1", &["Primeira notícia"]),
            page("tecnoblog", &["Terceira do blog"]),
        ]),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('4')));
    t.on_key(KeyEvent::from(KeyCode::Char('l')));
    t.apply(Msg::Feed(FEED, Ok(vec![page("g1", &["Primeira notícia"])])));
    let (_, s) = wide(&t);
    assert!(
        s.contains("g1 (1/1)") && s.contains("Primeira notícia"),
        "{s}"
    );
}

#[test]
fn a_failed_portal_shows_its_error_only_on_its_own_page() {
    let mut t = tab();
    t.apply(Msg::Feed(
        FEED,
        Ok(vec![
            page("g1", &["Primeira notícia"]),
            crate::home_src::feed::FeedPage {
                source: "tecnoblog".into(),
                items: Err("HTTP 503".into()),
            },
        ]),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('4')));
    let (_, s) = wide(&t);
    assert!(
        s.contains("Primeira notícia") && !s.contains("HTTP 503"),
        "{s}"
    );
    t.on_key(KeyEvent::from(KeyCode::Right));
    let (_, s) = wide(&t);
    assert!(s.contains("HTTP 503") && !s.contains("Primeira"), "{s}");
}

fn ip_tab() -> HomeTab {
    tab()
}

fn trace(ip: &str) -> Option<Trace> {
    Some(Trace {
        ip: ip.into(),
        country: Some("BR".into()),
    })
}

#[test]
fn ipinfo_aligns_labels_in_seven_columns_and_explains_each_state() {
    let mut t = ip_tab();
    let now = Instant::now();
    t.apply_at(Msg::IpTrace(IP, trace("200.171.246.151")), "10:00:00", now);
    let (_, s) = wide(&t);
    for line in ["     IP 200.171.246.151", "   País BR", "  Desde 10:00:00"] {
        assert!(s.contains(line), "{line}: {s}");
    }
    assert!(s.contains("buscando detalhes…"), "pending: {s}");
    t.apply_at(
        Msg::IpLookup(
            IP,
            "200.171.246.151".into(),
            Some(IpDetails {
                city: Some("São Paulo".into()),
                region: Some("SP".into()),
                country: Some("BR".into()),
                org: Some("AS1 Org".into()),
                loc: Some("-23.5,-46.6".into()),
            }),
        ),
        "x",
        now,
    );
    let (_, s) = wide(&t);
    for line in [
        "     IP 200.171.246.151",
        " Cidade São Paulo",
        " Região SP",
        "   País BR",
        "    Org AS1 Org",
        "    Loc -23.5,-46.6",
        "  Desde 10:00:00",
    ] {
        assert!(s.contains(line), "{line}: {s}");
    }
    assert!(!s.contains("buscando detalhes"));
    t.apply_at(Msg::IpTrace(IP, None), "x", now);
    let (_, s) = tall(&t);
    assert!(s.contains("(sem conexão: mostrando o último IP)"), "{s}");
}

#[test]
fn ipinfo_partial_and_offline_without_ip() {
    let mut t = ip_tab();
    let now = Instant::now();
    t.apply_at(Msg::IpTrace(IP, None), "x", now);
    assert!(wide(&t).1.contains("(sem conexão: ainda sem IP)"));
    t.apply_at(Msg::IpTrace(IP, trace("1.2.3.4")), "10:00:00", now);
    t.apply_at(Msg::IpLookup(IP, "1.2.3.4".into(), None), "x", now);
    assert!(
        wide(&t)
            .1
            .contains("(detalhes indisponíveis, tentando de novo)")
    );
}

#[test]
fn urlcheck_draws_one_line_per_url_with_status_colors_and_ms() {
    let mut t = tab();
    t.on_key(KeyEvent::from(KeyCode::Char('n')));
    t.apply(Msg::UrlCheck(
        URL,
        vec![
            (
                "https://github.com".into(),
                crate::home_src::UrlState::Up {
                    status: 200,
                    ms: 120,
                },
            ),
            (
                "https://x.io".into(),
                crate::home_src::UrlState::Down("tempo esgotado".into()),
            ),
        ],
    ));
    let buf = draw_buf(&t, 150, 20);
    let s = text(&buf);
    assert!(
        s.contains("● no ar") && s.contains("https://github.com") && s.contains("120 ms"),
        "{s}"
    );
    assert!(
        s.contains("✕ fora do ar") && s.contains("https://x.io") && s.contains("tempo esgotado"),
        "{s}"
    );
    let (x, y) = find(&buf, "● no ar").unwrap();
    assert_eq!(buf[(x, y)].style().fg, Some(Theme::GPU.ok));
    let (x, y) = find(&buf, "✕ fora").unwrap();
    assert_eq!(buf[(x, y)].style().fg, Some(Theme::GPU.bad));
}

#[test]
fn hints_follow_the_focused_panel() {
    let mut t = tab();
    let keys = |t: &HomeTab| hints(t).iter().map(|(k, _)| *k).collect::<Vec<_>>();
    assert!(keys(&t).contains(&"j/k") && !keys(&t).contains(&"h/l"));
    t.on_key(KeyEvent::from(KeyCode::Char('3')));
    assert!(keys(&t).contains(&"h/l") && keys(&t).contains(&"o P I") && keys(&t).contains(&"s"));
}

#[test]
fn weather_draws_the_wttr_art_in_its_own_colors_and_never_leaks_escapes() {
    let mut t = tab();
    t.apply(Msg::Weather(
        1,
        crate::home_src::parse_weather(crate::home_src::testutil::WTTR_ANSI)
            .map_err(|e| e.to_string()),
    ));
    let (buf, s) = wide(&t);
    assert!(
        !s.contains('\x1b') && !s.contains("[38;5") && !s.contains("[0m") && !s.contains("[1m"),
        "{s}"
    );
    for line in [
        "Previsão do tempo para: Sao Paulo",
        ".-.",
        "(   ).",
        "Chuva moderada",
        "+19(20) °C",
        "→ 9 km/h",
    ] {
        assert!(s.contains(line), "{line}: {s}");
    }
    // the cloud keeps wttr's gray (38;5;240) and the temperature its cube color (38;5;190)
    let (x, y) = find(&buf, ".-.").unwrap();
    assert_eq!(
        buf[(x, y)].style().fg,
        Some(ratatui::style::Color::Rgb(88, 88, 88))
    );
    assert!(
        buf[(x, y)]
            .style()
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD)
    );
    let (x, y) = find(&buf, "+19").unwrap();
    assert_eq!(
        buf[(x, y)].style().fg,
        Some(ratatui::style::Color::Rgb(215, 255, 0))
    );
    // text wttr left uncolored uses the theme's text color
    let (x, y) = find(&buf, "Chuva").unwrap();
    assert_eq!(buf[(x, y)].style().fg, Some(Theme::GPU.text));
}

fn own_prs(n: u64) -> Vec<PullRequest> {
    (1..=n)
        .map(|i| {
            pr(
                100 + i,
                &format!("my pull request number {i} with a rather long title to be cut"),
            )
        })
        .collect()
}

/// The first grid row is 10 lines and the others share the rest: at 50 lines a GitHub panel has 8 inner lines.
#[test]
fn github_with_seven_own_prs_shows_the_first_and_follows_the_selection_to_the_seventh() {
    let mut t = tab();
    t.apply(Msg::Github(
        GH1,
        Ok(vec![report(
            "acme-org/acme-frontend",
            vec![],
            own_prs(7),
        )]),
    ));
    let (buf, s) = wide(&t);
    assert!(
        s.contains("#101")
            && s.contains("My Pull Requests")
            && s.contains("PRs 3  Issues 2  Stars 7"),
        "first PR without pressing anything: {s}"
    );
    assert!(!s.contains("#107"), "the seventh does not fit yet: {s}");
    assert!(s.contains('…'), "long titles are cut with an ellipsis: {s}");
    assert!(find(&buf, "#101").is_some());
    t.on_key(KeyEvent::from(KeyCode::Char('3')));
    for _ in 0..6 {
        t.on_key(KeyEvent::from(KeyCode::Char('j')));
    }
    let (buf, s) = wide(&t);
    assert!(
        s.contains("#107"),
        "the seventh follows the selection into view: {s}"
    );
    let (x, y) = find(&buf, "#107").unwrap();
    assert_eq!(
        buf[(x + 10, y)].style().bg,
        Some(Theme::GPU.selected_bg),
        "and is the selected row"
    );
    assert_eq!(
        t.on_key(KeyEvent::from(KeyCode::Enter)),
        Some("https://github.com/a/one/pull/107".into())
    );
    // back to the top: the first is selected and visible again
    t.on_key(KeyEvent::from(KeyCode::Home));
    let (buf, s) = wide(&t);
    assert!(s.contains("#101") && !s.contains("#107"), "{s}");
    let (x, y) = find(&buf, "#101").unwrap();
    assert_eq!(buf[(x + 10, y)].style().bg, Some(Theme::GPU.selected_bg));
}

#[test]
fn github_marks_the_section_that_holds_the_selection_and_lists_both_sections() {
    let mut t = tab();
    t.apply(Msg::Github(
        GH1,
        Ok(vec![report(
            "a/one",
            vec![pr(11, "review me"), pr(12, "and me")],
            own_prs(2),
        )]),
    ));
    t.on_key(KeyEvent::from(KeyCode::Char('3')));
    let (buf, s) = tall(&t);
    assert!(
        s.contains("▸ Open Review Requests")
            && s.contains("My Pull Requests")
            && !s.contains("▸ My Pull Requests"),
        "{s}"
    );
    assert!(
        s.contains("#11") && s.contains("review me") && s.contains("ana") && s.contains("#101"),
        "{s}"
    );
    for _ in 0..2 {
        t.on_key(KeyEvent::from(KeyCode::Char('j')));
    }
    let (_, s) = tall(&t);
    assert!(
        s.contains("▸ My Pull Requests") && !s.contains("▸ Open Review Requests"),
        "selection moved to my PRs: {s}"
    );
    assert_eq!(
        t.on_key(KeyEvent::from(KeyCode::Enter)),
        Some("https://github.com/a/one/pull/101".into())
    );
    let _ = buf;
}

fn todo_tab() -> HomeTab {
    let cfg = crate::home_cfg::parse(
        "[[page]]\nname = \"t\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n\
         [[page.panel]]\nkind = \"todoist\"\ntop = 0\nleft = 0\n",
    )
    .unwrap();
    HomeTab::new(cfg, None)
}

fn todo(content: &str, due: Option<&str>, priority: u8) -> crate::home_src::todoist::Task {
    crate::home_src::todoist::Task {
        id: "1".into(),
        content: content.into(),
        due: due.map(String::from),
        priority,
        description: String::new(),
        labels: Vec::new(),
        due_string: None,
    }
}

#[test]
fn todoist_lists_tasks_with_due_dates_and_shows_the_prompt_and_the_note() {
    let mut t = todo_tab();
    t.apply_at(
        Msg::Todoist(
            0,
            Ok(vec![
                todo("pagar a luz", Some("2026-01-05"), 4),
                todo("sem data", None, 1),
            ]),
        ),
        "",
        std::time::Instant::now(),
    );
    let out = render(&t, 50, 8);
    assert!(out.contains("Todoist 1"), "{out}");
    assert!(
        out.contains("● pagar a luz") && out.contains("05/01"),
        "{out}"
    );
    assert!(out.contains("● sem data"), "{out}");

    t.on_key(KeyEvent::from(KeyCode::Char('a')));
    for c in "ligar".chars() {
        t.on_key(KeyEvent::from(KeyCode::Char(c)));
    }
    let out = render(&t, 50, 8);
    assert!(out.contains("+ ligar▏"), "{out}");
    assert!(
        hints(&t).iter().any(|(k, _)| *k == "Esc"),
        "typing shows the typing hints"
    );

    t.on_key(KeyEvent::from(KeyCode::Esc));
    t.apply_at(
        Msg::TodoistAct(0, Err("HTTP 500".into())),
        "",
        std::time::Instant::now(),
    );
    assert!(render(&t, 50, 8).contains("HTTP 500"));
}

#[test]
fn todoist_overdue_date_is_red_and_future_is_muted() {
    let mut t = todo_tab();
    t.apply_at(
        Msg::Todoist(
            0,
            Ok(vec![
                todo("velha", Some("2000-01-01"), 1),
                todo("futura", Some("2999-12-31"), 1),
            ]),
        ),
        "",
        std::time::Instant::now(),
    );
    let buf = draw_buf(&t, 40, 6);
    let th = Theme::GPU;
    let color_of = |needle: &str| {
        let y = (0..buf.area.height)
            .find(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, *y)].symbol().to_string())
                    .collect::<String>()
                    .contains(needle)
            })
            .unwrap();
        // the date sits at the right end of the row
        (0..buf.area.width)
            .rev()
            .map(|x| &buf[(x, y)])
            .find(|c| c.symbol().chars().all(|ch| ch.is_ascii_digit()))
            .unwrap()
            .fg
    };
    assert_eq!(color_of("velha"), th.bad);
    assert_eq!(color_of("futura"), th.muted);
}

#[test]
fn todoist_empty_filter_says_so() {
    let mut t = todo_tab();
    t.apply_at(Msg::Todoist(0, Ok(vec![])), "", std::time::Instant::now());
    assert!(render(&t, 50, 6).contains("nenhuma tarefa no filtro"));
}

#[test]
fn todoist_detail_shows_title_date_priority_labels_and_scrolls_the_description() {
    let mut t = todo_tab();
    let mut task = todo(
        "comprar pão e leite no mercado da esquina",
        Some("2026-10-31"),
        4,
    );
    task.due_string = Some("tomorrow".into());
    task.labels = vec!["casa".into(), "rua".into()];
    task.description = "primeira\nsegunda\nterceira\nquarta\nquinta\nsexta".into();
    t.apply_at(
        Msg::Todoist(0, Ok(vec![task])),
        "",
        std::time::Instant::now(),
    );
    t.on_key(KeyEvent::from(KeyCode::Char('v')));
    let out = render(&t, 40, 10);
    assert!(out.contains("comprar pão e leite no mercado da"), "{out}");
    assert!(out.contains("esquina"), "title wraps: {out}");
    assert!(out.contains("tomorrow (2026-10-31)"), "{out}");
    assert!(out.contains("prioridade: p1"), "api 4 is p1: {out}");
    assert!(out.contains("labels: casa, rua"), "{out}");
    assert!(out.contains("primeira") && !out.contains("sexta"), "{out}");
    assert!(hints(&t).iter().any(|(k, _)| *k == "v Esc"));
    for _ in 0..10 {
        t.on_key(KeyEvent::from(KeyCode::Char('j')));
    }
    let out = render(&t, 40, 10);
    assert!(out.contains("sexta") && !out.contains("comprar"), "{out}");
    t.on_key(KeyEvent::from(KeyCode::Esc));
    assert!(render(&t, 40, 10).contains("● comprar"));
}

#[test]
fn todoist_priority_labels_follow_the_todoist_scale() {
    for (api, shown) in [(4, "p1"), (3, "p2"), (2, "p3"), (1, "p4")] {
        let mut t = todo_tab();
        t.apply_at(
            Msg::Todoist(0, Ok(vec![todo("x", None, api)])),
            "",
            std::time::Instant::now(),
        );
        t.on_key(KeyEvent::from(KeyCode::Char('v')));
        assert!(render(&t, 30, 6).contains(&format!("prioridade: {shown}")));
    }
}

#[test]
fn todoist_edit_prompts_show_the_field_name_and_line_breaks_as_arrows() {
    let mut t = todo_tab();
    let mut task = todo("tarefa", None, 1);
    task.description = "a\nb".into();
    t.apply_at(
        Msg::Todoist(0, Ok(vec![task])),
        "",
        std::time::Instant::now(),
    );
    t.on_key(KeyEvent::from(KeyCode::Char('d')));
    assert!(render(&t, 40, 6).contains("descrição: a↵b▏"));
    assert!(hints(&t).iter().any(|(k, _)| *k == "Alt+⏎ Ctrl+J"));
    t.on_key(KeyEvent::from(KeyCode::Esc));
    t.on_key(KeyEvent::from(KeyCode::Char('e')));
    assert!(render(&t, 40, 6).contains("título: tarefa▏"));
    t.on_key(KeyEvent::from(KeyCode::Esc));
    t.on_key(KeyEvent::from(KeyCode::Char('D')));
    assert!(render(&t, 40, 6).contains("data: ▏"));
    assert!(!hints(&t).iter().any(|(k, _)| *k == "Alt+⏎ Ctrl+J"));
}

#[test]
fn wrap_breaks_on_words_newlines_and_long_words() {
    assert_eq!(wrap("aa bb cc", 5), vec!["aa bb", "cc"]);
    assert_eq!(wrap("a\n\nb", 5), vec!["a", "", "b"]);
    assert_eq!(wrap("abcdefg", 3), vec!["abc", "def", "g"]);
}

fn claude_tab() -> HomeTab {
    HomeTab::new(
        crate::home_cfg::parse(include_str!("../../docs/mr-smith-classico.toml")).unwrap(),
        None,
    )
}

fn sample_claude(profile: &str, ctx: f64) -> crate::home_src::claude::Claude {
    use crate::home_src::claude::*;
    Claude {
        pane: "1".into(),
        profile: profile.into(),
        state: AgentState::Working,
        state_ts: NOW as f64,
        tool: "Edit".into(),
        subagents: 1,
        snap: Snap {
            profile: profile.into(),
            cwd: "/srv/acme-frontend".into(),
            repo: "acme-frontend".into(),
            branch: "feature/authentication".into(),
            dirty: 1,
            commits: 4,
            stack: vec!["Laravel".into(), "Vue".into(), "PostgreSQL".into()],
            added: 12,
            modified: 8,
            removed: 0,
            ins: 842,
            del: 120,
            ctx_pct: Some(ctx),
            ctx_used: (ctx * 2000.0) as u64,
            ctx_size: 200_000,
            model: "Sonnet 5.5".into(),
            version: "2.1.318".into(),
        },
        request: "crie a ui de logging".into(),
        request_ts: Some((NOW - 72) as f64),
        first_ts: Some((NOW - 1020) as f64),
        last_ts: Some(NOW as f64),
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
                targets: vec!["src/logging.py".into()],
            },
        ],
        running_test: None,
        last_test: None,
        attention: None,
        files_read: 2,
        files_changed: 1,
        tools: 3,
        feed: vec![
            Step {
                phase: Phase::Explore,
                tool: "Read".into(),
                target: "/srv/app/update.ts".into(),
                failed: false,
            },
            Step {
                phase: Phase::Implement,
                tool: "Edit".into(),
                target: "src/logging.py".into(),
                failed: false,
            },
        ],
        activity: vec![
            0, 1, 3, 2, 0, 5, 1, 0, 0, 2, 4, 1, 0, 0, 3, 2, 1, 0, 6, 2, 1, 0, 0, 4,
        ],
    }
}

/// Feeds the sessions to every card of the Claude page .
fn feed_claude(t: &mut HomeTab, sessions: Vec<crate::home_src::claude::Claude>) {
    for id in 0..t.cfg.pages[0].panels.len() {
        t.apply(Msg::Claude(id, Ok(sessions.clone())));
    }
}

#[test]
fn the_claude_page_draws_every_card_with_both_accounts() {
    let mut t = claude_tab();
    let mut personal = sample_claude("PESSOAL", 71.0);
    personal.pane = "2".into();
    feed_claude(&mut t, vec![sample_claude("EMPRESA", 42.0), personal]);
    let s = render(&t, 180, 46);
    eprintln!("{s}");
    for needle in [
        "Claude Code v2.1.318",
        "Sonnet 5.5",
        "feature/authentication",
        "Dirty (1)",
        "4 commits",
        "Laravel",
        "PostgreSQL",
        "EMPRESA",
        "PESSOAL",
        " 42%",
        " 71%",
        "Session Map",
        "Sua solicitação",
        "arquivos adicionados",
        "Interações: 8",
        "Modelo atual:",
        "Quick info",
        "Sessões: 2 · 1 empresa · 1 pessoal",
    ] {
        assert!(s.contains(needle), "faltou {needle:?} em:\n{s}");
    }
}

#[test]
fn h_and_l_on_a_claude_card_switch_the_session_the_detail_cards_describe() {
    let mut t = claude_tab();
    let mut personal = sample_claude("PESSOAL", 71.0);
    personal.pane = "2".into();
    personal.snap.branch = "hotfix/pessoal".into();
    personal.state_ts = (NOW - 500) as f64; // older: the work session is the default
    feed_claude(&mut t, vec![sample_claude("EMPRESA", 42.0), personal]);
    assert_eq!(t.claude_sel, None);
    assert!(render(&t, 180, 46).contains("feature/authentication"));
    t.on_key(KeyEvent::from(KeyCode::Right));
    assert_eq!(t.claude_sel, Some(1));
    let s = render(&t, 180, 46);
    assert!(s.contains("hotfix/pessoal"), "{s}");
    t.on_key(KeyEvent::from(KeyCode::Char('h')));
    assert_eq!(t.claude_sel, Some(0));
    t.on_key(KeyEvent::from(KeyCode::Left));
    assert_eq!(t.claude_sel, Some(1), "dá a volta");
}

#[test]
fn the_claude_page_without_a_session_says_how_to_start_one() {
    let mut t = claude_tab();
    feed_claude(&mut t, Vec::new());
    assert!(render(&t, 150, 40).contains("nenhuma sessão do Claude rastreada"));
}

#[test]
fn page_hint_and_indicator_only_with_more_than_one_page() {
    let has_n = |t: &HomeTab| hints(t).iter().any(|(k, _)| *k == "n");
    let one = HomeTab::new(Config::default(), None);
    assert!(!has_n(&one) && has_n(&tab()));
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 30)).unwrap();
    let app = crate::app::App::with_home(Vec::new(), crate::app::Tab::Home, Vec::new(), false, one);
    term.draw(|f| draw(f, &app, &Theme::GPU)).unwrap();
    let buf = term.backend().buffer().clone();
    let all: String = (0..30u16)
        .map(|y| {
            (0..110u16)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect();
    assert!(!all.contains("página 1/1"), "{all}");
}
