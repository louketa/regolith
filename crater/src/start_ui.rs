//! Drawing of the INICIO tab: a block-letter logo with a theme gradient and a launcher menu.
//! State is just the selected index (`App::start_sel`); the keys live in `app.rs`.

use crate::app::App;
use crate::ui::{key_hints, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

/// Menu entries: (icon, name, key). The key is also what `App::start_run` dispatches on.
/// Icons are Nerd Font glyphs, like the nvim dashboard's.
pub const ITEMS: [(&str, &str, char); 17] = [
    ("\u{f233}", "Sistemas", 's'),
    ("\u{f0e4}", "Dashboard WTF", 'w'),
    ("\u{f1d3}", "Lazygit", 'g'),
    ("\u{f308}", "Lazydocker", 'd'),
    ("\u{f201}", "btop", 'b'),
    ("\u{f1bc}", "spotatui", 'f'),
    ("\u{f0ac}", "atac", 'i'),
    ("\u{f232}", "WhatsApp", 'z'),
    ("\u{f019}", "yt-dlp", 'v'),
    ("\u{f1fc}", "Temas", 't'),
    ("\u{f013}", "Configurações", 'o'),
    ("\u{e7c5}", "Nvim", 'n'),
    ("\u{e76e}", "pgcli", 'c'),
    ("\u{f1c0}", "lazysql", 'l'),
    ("\u{f120}", "SSH", 'r'),
    ("\u{f0d0}", "Claude", 'a'),
    ("\u{f08b}", "Sair", 'q'),
];

/// Same width as the snacks dashboard's key list.
const MENU_WIDTH: u16 = 60;
const GAP_ROWS: u16 = 1;
/// Seconds for the shader bands to travel one full accent -> accent2 -> accent cycle.
const PERIOD: f32 = 5.0;

/// Pixel bitmap of one character of "regolith" (`#` = filled); `big` is the 7-row font.
fn glyph(c: char, big: bool) -> Vec<&'static str> {
    let rows: &[&str] = match (c, big) {
        ('r', true) => &[
            "#### ", "#   #", "#   #", "#### ", "# #  ", "#  # ", "#   #",
        ],
        ('e', true) => &[
            "#####", "#    ", "#    ", "#### ", "#    ", "#    ", "#####",
        ],
        ('g', true) => &[
            " ####", "#    ", "#    ", "# ###", "#   #", "#   #", " ### ",
        ],
        ('o', true) => &[
            " ### ", "#   #", "#   #", "#   #", "#   #", "#   #", " ### ",
        ],
        ('l', true) => &[
            "#    ", "#    ", "#    ", "#    ", "#    ", "#    ", "#####",
        ],
        ('t', true) => &[
            "#####", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ",
        ],
        ('h', true) => &[
            "#   #", "#   #", "#   #", "#####", "#   #", "#   #", "#   #",
        ],
        ('i', true) => &["###", " # ", " # ", " # ", " # ", " # ", "###"],
        (_, true) => &["   ", "   ", "   ", "###", "###", "   ", "   "],
        ('r', false) => &["#### ", "#   #", "#### ", "# #  ", "#  # "],
        ('e', false) => &["#####", "#    ", "#### ", "#    ", "#####"],
        ('g', false) => &[" ####", "#    ", "# ###", "#   #", " ### "],
        ('o', false) => &[" ### ", "#   #", "#   #", "#   #", " ### "],
        ('l', false) => &["#    ", "#    ", "#    ", "#    ", "#####"],
        ('t', false) => &["#####", "  #  ", "  #  ", "  #  ", "  #  "],
        ('h', false) => &["#   #", "#   #", "#####", "#   #", "#   #"],
        ('i', false) => &["###", " # ", " # ", " # ", "###"],
        (_, false) => &["   ", "   ", "###", "   ", "   "],
    };
    rows.to_vec()
}

/// Filled cells of "regolith", one inner Vec per row. Letters are separated by one empty column;
/// the big font makes every pixel two columns wide for a thick stroke.
fn logo_bitmap(big: bool) -> Vec<Vec<bool>> {
    let scale = if big { 2 } else { 1 };
    let mut rows = vec![Vec::new(); if big { 7 } else { 5 }];
    for (n, c) in "regolith".chars().enumerate() {
        for (row, line) in rows.iter_mut().zip(glyph(c, big)) {
            if n > 0 {
                row.push(false);
            }
            for ch in line.chars() {
                row.extend(std::iter::repeat_n(ch == '#', scale));
            }
        }
    }
    rows
}

/// Linear blend of two theme colors; anything that is not RGB keeps the start color.
fn lerp(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) => {
            let mix =
                |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
            Color::Rgb(mix(ar, br), mix(ag, bg), mix(ab, bb))
        }
        _ => a,
    }
}

/// Shader: accent <-> accent2 bands that slide diagonally with time `t` (seconds).
/// Rows are grouped in bands of two for a blocky look.
fn shade(th: &Theme, x: usize, y: usize, t: f32) -> Color {
    let phase = x as f32 * 0.045 + (y / 2) as f32 * 0.13 - t / PERIOD;
    let wave = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
    lerp(th.accent, th.accent2, wave)
}

/// Width and height of the logo in cells, including the 1-cell shadow.
fn logo_size(big: bool) -> (u16, u16) {
    let bits = logo_bitmap(big);
    (bits[0].len() as u16 + 1, bits.len() as u16 + 1)
}

/// What fits on screen: which logo, a blank row between menu items (as in the nvim
/// dashboard) and the footer line. The first combination that fits wins; nothing fitting means plain text.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    logo: Option<bool>,
    gap: bool,
    footer: bool,
}

impl Look {
    const PLAIN: Look = Look {
        logo: None,
        gap: false,
        footer: false,
    };

    fn menu_rows(self) -> u16 {
        let n = ITEMS.len() as u16;
        if self.gap { n * 2 - 1 } else { n }
    }

    fn height(self) -> u16 {
        let title = self.logo.map_or(1, |big| logo_size(big).1);
        let footer = if self.footer { 2 } else { 0 };
        title + GAP_ROWS + self.menu_rows() + footer
    }
}

fn pick_look(area: Rect) -> Look {
    let mut candidates = Vec::new();
    // the big logo outranks the blank rows between entries
    for big in [true, false] {
        for gap in [true, false] {
            candidates.push(Look {
                logo: Some(big),
                gap,
                footer: true,
            });
        }
    }
    candidates
        .into_iter()
        .find(|look| {
            look.logo.is_some_and(|big| area.width >= logo_size(big).0)
                && look.height() <= area.height
        })
        .unwrap_or(Look::PLAIN)
}

/// Solid letters plus a thin line outline of the same shape shifted one cell down and right.
fn draw_logo(buf: &mut Buffer, area: Rect, th: &Theme, big: bool, t: f32) {
    let bits = logo_bitmap(big);
    let w = bits[0].len();
    let at = |y: usize, x: usize| bits.get(y).and_then(|r| r.get(x)).copied().unwrap_or(false);
    // cell (y, x) belongs to the shifted copy
    let shifted = |y: usize, x: usize| y > 0 && x > 0 && at(y - 1, x - 1);
    for y in 0..=bits.len() {
        for x in 0..=w {
            let color = shade(th, x, y, t);
            let (symbol, color) = if at(y, x) {
                ("█", color)
            } else if shifted(y, x) {
                let symbol = match (shifted(y + 1, x), shifted(y, x + 1)) {
                    (false, false) => "┘",
                    (false, true) => "─",
                    (true, false) => "│",
                    (true, true) => continue,
                };
                (symbol, lerp(color, th.muted, 0.5))
            } else {
                continue;
            };
            buf[(area.x + x as u16, area.y + y as u16)]
                .set_symbol(symbol)
                .set_fg(color);
        }
    }
}

/// Rows `selected` can be seen in when only `height` of the menu fit.
fn window(selected: usize, height: usize) -> std::ops::Range<usize> {
    let start = (selected + 1).saturating_sub(height);
    start..(start + height).min(ITEMS.len())
}

/// Icon, name and key like a snacks dashboard key: all in the second accent, the key flush right, and no
/// selection bar: the selected entry gets a block cursor on the first letter of its name.
fn menu_line(i: usize, selected: bool, width: u16, th: &Theme) -> Line<'static> {
    let (icon, name, key) = ITEMS[i];
    let base = Style::default().fg(th.accent2);
    let used = icon.chars().count() + 2 + name.chars().count() + 1;
    let pad = usize::from(width).saturating_sub(used);
    let mut spans = vec![Span::styled(format!("{icon}  "), base)];
    let mut letters = name.chars();
    if let (true, Some(first)) = (selected, letters.next()) {
        spans.push(Span::styled(
            first.to_string(),
            Style::default()
                .fg(th.accent)
                .add_modifier(Modifier::REVERSED),
        ));
        spans.push(Span::styled(letters.as_str().to_string(), base));
    } else {
        spans.push(Span::styled(name.to_string(), base));
    }
    spans.push(Span::styled(" ".repeat(pad), base));
    spans.push(Span::styled(
        key.to_string(),
        base.add_modifier(Modifier::BOLD),
    ));
    Line::from(spans)
}

/// Logo (or plain title when it does not fit), the menu and the footer, centered in `area`; `t` is the
/// shader time in seconds. Mirrors the nvim (snacks) dashboard: blank row after the logo, a blank row between
/// menu entries and a pink footer line below the menu.
pub fn draw_body(f: &mut Frame, area: Rect, th: &Theme, selected: usize, t: f32, footer: &str) {
    let look = pick_look(area);
    let title_h = look.logo.map_or(1, |big| logo_size(big).1);
    let total = look.height().min(area.height);
    let top = area.y + (area.height - total) / 2;
    if let Some(big) = look.logo {
        let (w, h) = logo_size(big);
        let rect = Rect::new(area.x + (area.width - w) / 2, top, w, h);
        draw_logo(f.buffer_mut(), rect, th, big, t);
    } else if area.height > 0 {
        let line = Line::styled("regolith", th.bold(th.accent)).centered();
        f.render_widget(Paragraph::new(line), Rect::new(area.x, top, area.width, 1));
    }
    let y = top + title_h + GAP_ROWS;
    let step = if look.gap { 2 } else { 1 };
    let visible = usize::from((area.y + area.height).saturating_sub(y)).min(ITEMS.len());
    let width = MENU_WIDTH.min(area.width);
    let x = area.x + (area.width - width) / 2;
    for (row, i) in window(selected, visible).enumerate() {
        let line = menu_line(i, i == selected, width, th);
        f.render_widget(
            Paragraph::new(line),
            Rect::new(x, y + row as u16 * step, width, 1),
        );
    }
    if look.footer {
        let line = Line::styled(footer.to_string(), Style::default().fg(th.accent)).centered();
        f.render_widget(
            Paragraph::new(line),
            Rect::new(area.x, y + look.menu_rows() + 1, area.width, 1),
        );
    }
}

/// Accounts offered by the Claude entry: (name, key). Order = `App::claude_menu` index.
pub const CLAUDE_MODES: [(&str, char); 2] = [("claude-work", 'w'), ("claude-personal", 'p')];

/// Small popup over the menu to pick the Claude account.
fn draw_claude_menu(f: &mut Frame, th: &Theme, selected: usize) {
    let area = f.area();
    let (w, h) = (
        30.min(area.width),
        (CLAUDE_MODES.len() as u16 + 2).min(area.height),
    );
    let rect = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    );
    let lines: Vec<Line> = CLAUDE_MODES
        .iter()
        .enumerate()
        .map(|(i, (name, key))| {
            let style = if i == selected {
                Style::default()
                    .fg(th.accent2)
                    .bg(th.selected_bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(th.text)
            };
            let pad = usize::from(w).saturating_sub(name.chars().count() + 7);
            Line::from(vec![
                Span::styled(format!(" {name}{} ", " ".repeat(pad)), style),
                Span::styled(
                    format!("{key} "),
                    if i == selected {
                        style
                    } else {
                        th.bold(th.accent)
                    },
                ),
            ])
        })
        .collect();
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(th.accent))
        .title(Line::styled(" Claude · modo ", th.bold(th.accent)));
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Wall clock for the shader, wrapped so the f32 keeps sub-second precision.
fn shader_time() -> f32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    (secs % (PERIOD as f64 * 720.0)) as f32
}

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let [strip_area, body, footer, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);
    let version = format!(
        "\u{26a1} regolith v{} · {} sistema(s)",
        env!("CARGO_PKG_VERSION"),
        (0..app.services.len())
            .filter(|&i| !app.is_hidden(i))
            .count()
    );
    draw_body(f, body, th, app.start_sel, shader_time(), &version);
    // a warning (e.g. "pick a system first") takes the bottom row; without one it stays empty
    if let Some(notice) = &app.notice {
        let line = Line::styled(notice.clone(), Style::default().fg(th.warn));
        f.render_widget(Paragraph::new(line.centered()), footer);
    }
    if let Some(sel) = app.claude_menu {
        draw_claude_menu(f, th, sel);
        let hints = [
            ("j/k", "mover"),
            ("⏎", "abrir"),
            ("w/p", "work/personal"),
            ("Esc", "voltar"),
        ];
        f.render_widget(Paragraph::new(key_hints(&hints, th)), help);
        return;
    }
    let hints = [
        ("j/k", "mover"),
        ("⏎", "abrir"),
        ("tecla", "atalho do item"),
        (app.tab_keys(), "aba"),
        ("?", "ajuda"),
        ("q", "sair"),
    ];
    f.render_widget(Paragraph::new(key_hints(&hints, th)), help);
}

#[cfg(test)]
mod tests;
