use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

const FOOTER: &str = "\u{26a1} regolith v0 · 2 sistema(s)";

fn render(w: u16, h: u16, selected: usize) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_body(f, f.area(), &Theme::GPU, selected, 0.0, FOOTER))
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

fn render_at(w: u16, h: u16, th: &Theme, t: f32) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_body(f, f.area(), th, 0, t, FOOTER))
        .unwrap();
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
    let buf = render(100, 30, 0);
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
    let wide = text(&render(110, 30, 0));
    assert!(wide.lines().any(|l| l.trim().chars().count() >= 80));
    let mid = text(&render(60, 26, 0));
    assert!(mid.contains('█') && mid.lines().all(|l| l.trim().chars().count() <= 60));
    assert!(!text(&render(30, 24, 0)).contains('█'));
    // too short for any logo
    assert!(!text(&render(100, 12, 0)).contains('█'));
}

#[test]
fn tiny_areas_do_not_panic() {
    for (w, h) in [(0, 0), (1, 1), (5, 3), (40, 0), (0, 20), (100, 7)] {
        render(w, h, 7);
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
fn the_menu_lists_all_items_with_their_keys_aligned() {
    let buf = render(60, 24, 0);
    let rows: Vec<String> = text(&buf).lines().map(str::to_string).collect();
    for (_, name, key) in ITEMS {
        let row = rows
            .iter()
            .find(|r| r.contains(name))
            .unwrap_or_else(|| panic!("{name}"));
        assert!(row.trim_end().ends_with(key), "{name}: {row:?}");
    }
    let ends: Vec<usize> = ITEMS
        .iter()
        .map(|(_, n, _)| {
            rows.iter()
                .find(|r| r.contains(n))
                .unwrap()
                .trim_end()
                .chars()
                .count()
        })
        .collect();
    assert!(
        ends.windows(2).all(|w| w[0] == w[1]),
        "key column aligned: {ends:?}"
    );
}

#[test]
fn the_selected_item_has_a_block_cursor_on_its_first_letter_and_no_bar() {
    let buf = render(60, 24, 2);
    let reversed: Vec<(u16, u16)> = (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .filter(|&(x, y)| buf[(x, y)].modifier.contains(Modifier::REVERSED))
        .collect();
    assert_eq!(reversed.len(), 1, "one cursor cell: {reversed:?}");
    let (x, y) = reversed[0];
    assert_eq!(buf[(x, y)].symbol(), "L");
    assert_eq!(buf[(x, y)].fg, Theme::GPU.accent);
    let row: String = (0..buf.area.width)
        .map(|x| buf[(x, y)].symbol().to_string())
        .collect();
    assert!(row.contains("Lazygit"));
    let bar = (0..buf.area.height)
        .any(|y| (0..buf.area.width).any(|x| buf[(x, y)].bg == Theme::GPU.selected_bg));
    assert!(!bar, "no selection bar, like the snacks dashboard");
}

#[test]
fn the_menu_is_cyan_like_the_nvim_dashboard_and_the_footer_is_pink() {
    let th = Theme::GPU;
    let buf = render(100, 50, 0);
    let find = |needle: &str| {
        let out = text(&buf);
        let (y, row) = out
            .lines()
            .enumerate()
            .find(|(_, r)| r.contains(needle))
            .unwrap_or_else(|| panic!("{needle}"));
        (
            row.chars()
                .position(|c| c == needle.chars().next().unwrap())
                .unwrap()
                .min(99) as u16,
            y as u16,
        )
    };
    // text of an unselected entry, its icon and its key are all accent2; the key is bold
    let (x, y) = find("Lazygit");
    assert_eq!(buf[(x, y)].fg, th.accent2);
    let key = (0..buf.area.width)
        .rev()
        .find(|&x| buf[(x, y)].symbol() == "g")
        .unwrap();
    assert_eq!(
        (
            buf[(key, y)].fg,
            buf[(key, y)].modifier.contains(Modifier::BOLD)
        ),
        (th.accent2, true)
    );
    let icon = (0..x)
        .find(|&x| buf[(x, y)].symbol() == ITEMS[2].0)
        .expect("icon");
    assert_eq!(buf[(icon, y)].fg, th.accent2);
    // the footer uses the first accent
    let (x, y) = find("regolith v0");
    assert_eq!(buf[(x, y)].fg, th.accent);
}

#[test]
fn a_roomy_terminal_gets_the_snacks_layout() {
    let out = text(&render(100, 50, 0));
    let rows: Vec<&str> = out.lines().collect();
    let row_of = |needle: &str| {
        rows.iter()
            .position(|r| r.contains(needle))
            .unwrap_or_else(|| panic!("{needle}"))
    };
    // a blank row between entries
    assert_eq!(row_of("Dashboard WTF") - row_of("Sistemas"), 2);
    assert!(rows[row_of("Sistemas") + 1].trim().is_empty());
    // the key column sits at the right edge of a 60-column list
    let first = rows[row_of("Sistemas")];
    let (start, end) = (
        first.chars().position(|c| c != ' ').unwrap(),
        first.trim_end().chars().count(),
    );
    assert_eq!(end - start, usize::from(MENU_WIDTH), "{first:?}");
    // blank row after the last entry, then the footer
    let last = row_of("Sair");
    assert!(rows[last + 1].trim().is_empty() && rows[last + 2].contains("regolith v0"));
}

#[test]
fn the_layout_gives_up_the_blank_rows_before_shrinking_the_logo_when_the_terminal_is_short() {
    let big = |gap| Look {
        logo: Some(true),
        gap,
        footer: true,
    };
    let rect = |h| Rect::new(0, 0, 100, h);
    assert_eq!(pick_look(rect(50)), big(true));
    assert_eq!(
        pick_look(rect(big(true).height() - 1)),
        big(false),
        "the blank rows go first"
    );
    assert_eq!(pick_look(rect(big(false).height())), big(false));
    let small = Look {
        logo: Some(false),
        gap: false,
        footer: true,
    };
    assert_eq!(
        pick_look(rect(small.height())),
        small,
        "then the logo shrinks"
    );
    assert_eq!(pick_look(rect(12)), Look::PLAIN);
}

#[test]
fn a_narrow_terminal_falls_back_to_plain_text() {
    let buf = render(30, 24, 0);
    let out = text(&buf);
    assert!(out.contains("regolith"));
    assert!(!out.contains('█'));
    assert!(out.contains("Sistemas") && out.contains("Sair"));
}

#[test]
fn a_short_terminal_keeps_the_selected_item_visible() {
    let last = ITEMS.len() - 1; // "Sair"
    let buf = render(60, 6, last);
    assert!(text(&buf).contains("Sair"));
    assert_eq!(window(last, 3), last - 2..last + 1);
    assert_eq!(window(0, 3), 0..3);
}
