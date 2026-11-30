use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn menu(w: u16, h: u16, selected: usize) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_menu(f, &Theme::GPU, selected, "[ ]"))
        .unwrap();
    term.backend().buffer().clone()
}

fn text(buf: &Buffer) -> String {
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn render(w: u16, h: u16) -> Buffer {
    render_at(w, h, &Theme::GPU, 0.0)
}

fn render_at(w: u16, h: u16, th: &Theme, t: f32) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_body(f, f.area(), th, t)).unwrap();
    term.backend().buffer().clone()
}

fn block_colors(buf: &Buffer) -> Vec<Color> {
    (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .filter(|&(x, y)| buf[(x, y)].symbol() == "█")
        .map(|(x, y)| buf[(x, y)].fg)
        .collect()
}

#[test]
fn the_big_logo_has_solid_letters_and_a_thin_outline() {
    let buf = render(100, 30);
    let out = text(&buf);
    assert!(block_colors(&buf).len() > 150, "thick filled letters");
    assert!(
        out.contains('─') && out.contains('│') && out.contains('┘'),
        "line outline"
    );
    assert!(!out.contains('░'));
    let widest = out.lines().map(|l| l.trim().chars().count()).max().unwrap();
    assert!((80..=100).contains(&widest), "big logo width {widest}");
}

#[test]
fn the_shader_moves_with_time_and_is_deterministic() {
    let th = Theme::GPU;
    let a = render_at(100, 30, &th, 0.0);
    let b = render_at(100, 30, &th, 1.3);
    assert_ne!(block_colors(&a), block_colors(&b));
    assert_eq!(a, render_at(100, 30, &th, 0.0));
}

#[test]
fn the_shader_follows_the_theme() {
    let mut th = Theme::GPU;
    let before = block_colors(&render_at(100, 30, &th, 0.0));
    th.accent = Color::Rgb(255, 0, 0);
    assert_ne!(before, block_colors(&render_at(100, 30, &th, 0.0)));
}

#[test]
fn the_logo_steps_down_with_the_width() {
    // 110 columns: big logo (about 84 wide); 60 columns: the small one (about 46); 30: plain text
    let wide = text(&render(110, 30));
    assert!(wide.lines().any(|l| l.trim().chars().count() >= 80));
    let mid = text(&render(60, 26));
    assert!(mid.contains('█') && mid.lines().all(|l| l.trim().chars().count() <= 60));
    assert!(!text(&render(30, 24)).contains('█'));
    // too short for any logo
    assert!(!text(&render(100, 8)).contains('█'));
}

#[test]
fn tiny_areas_do_not_panic() {
    for (w, h) in [(0, 0), (1, 1), (5, 3), (40, 0), (0, 20), (100, 7)] {
        render(w, h);
        menu(w, h, 7);
    }
}

#[test]
fn the_gradient_follows_the_theme() {
    let (a, b) = (Color::Rgb(0, 0, 0), Color::Rgb(200, 100, 50));
    assert_eq!(lerp(a, b, 0.0), a);
    assert_eq!(lerp(a, b, 1.0), b);
    assert_eq!(lerp(a, b, 0.5), Color::Rgb(100, 50, 25));
}

#[test]
fn the_home_shows_only_the_logo_and_the_help_entry() {
    let out = text(&render(100, 50));
    assert!(out.contains('█') && out.contains("Ajuda  ?"));
    for (_, name, _) in ITEMS {
        assert!(!out.contains(name), "{name}");
    }
    assert!(!out.contains("regolith v"));
}

#[test]
fn a_narrow_terminal_falls_back_to_plain_text() {
    let out = text(&render(30, 24));
    assert!(out.contains("regolith") && out.contains("Ajuda"));
    assert!(!out.contains('█'));
}

#[test]
fn the_popup_lists_every_app_with_its_key_and_the_tabs() {
    let out = text(&menu(80, 30, 0));
    for (icon, name, key) in ITEMS {
        // icon + name only exists in the apps column ("Sistemas" is also a tab)
        let label = format!("{icon}  {name}");
        let row = out
            .lines()
            .find(|r| r.contains(&label))
            .unwrap_or_else(|| panic!("{name}"));
        let rest = &row[row.find(&label).unwrap() + label.len()..];
        assert!(rest.trim_start().starts_with(key), "{name}: {row:?}");
    }
    for (name, _) in TABS {
        assert!(out.contains(name), "{name}");
    }
    assert!(out.contains("[ ]"));
}

#[test]
fn the_selected_app_has_a_block_cursor_on_its_first_letter() {
    let buf = menu(80, 30, 2);
    let reversed: Vec<(u16, u16)> = (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .filter(|&(x, y)| buf[(x, y)].modifier.contains(Modifier::REVERSED))
        .collect();
    assert_eq!(reversed.len(), 1, "one cursor cell: {reversed:?}");
    assert_eq!(buf[reversed[0]].symbol(), "L");
}

#[test]
fn a_short_popup_keeps_the_selected_item_visible() {
    let last = ITEMS.len() - 1; // "Sair"
    assert!(text(&menu(40, 8, last)).contains("Sair"));
    assert_eq!(window(last, 3), last - 2..last + 1);
    assert_eq!(window(0, 3), 0..3);
}
