//! Drawing of the CALC tab (state lives in `calc_tab`, the keys in `calc_pad`). Left column: the display (the line
//! being typed, with its live result) over the keypad. Right column: the history over a card with the last result in
//! other bases and the variables. Terminals too small for the keypad get the history and the display only.

use crate::app::App;
use crate::calc_pad::{COLS, Kind, PAD, ROWS};
use crate::calc_src::{format_num, group, radix_views};
use crate::calc_tab::{CalcTab, Mode};
use crate::ui::{fit, key_hints, panel, panel_for, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

/// Columns of one key; the keypad is `COLS` of them plus the panel border.
const KEY_W: u16 = 7;
const PAD_W: u16 = KEY_W * COLS as u16 + 2;
/// Room the right column needs to be worth showing next to the keypad.
const RIGHT_MIN: u16 = 30;
const DISPLAY_H: u16 = 3;
/// Rows of the keypad panel with 3-row keys (boxed) and with 1-row keys (compact), borders included.
const PAD_BOXED_H: u16 = ROWS as u16 * 3 + 2;
const PAD_COMPACT_H: u16 = ROWS as u16 + 2;
/// Height of the details card, and the smallest right column that still shows it.
const DETAILS_H: u16 = 7;
const DETAILS_MIN_RIGHT_H: u16 = 14;

const EMPTY_HELP: &str = "  Digite uma conta e aperte ⏎, ou aperte as teclas ao lado (Esc troca de modo).\n\n  2^10          sqrt(144)       x = 5        x * 3\n  0xff + 1      sin(90)         ans / 4      max(1;7;3)\n\n  + - * / % ^   parênteses   pi e tau   ans = último resultado\n  Funções: sqrt cbrt abs sin cos tan asin acos atan ln log log2 exp\n  floor ceil round trunc min max pow   (ângulos em graus, argumentos com ;)";

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let tab = &app.calc;
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    let pad_fits = body.width >= PAD_W + RIGHT_MIN && body.height >= DISPLAY_H + PAD_COMPACT_H;
    if pad_fits {
        let [left, right] =
            Layout::horizontal([Constraint::Length(PAD_W), Constraint::Min(RIGHT_MIN)]).areas(body);
        let [display, pad] = Layout::vertical([
            Constraint::Length(DISPLAY_H),
            Constraint::Min(PAD_COMPACT_H),
        ])
        .areas(left);
        draw_display(f, display, tab, th);
        draw_pad(f, pad, tab, th);
        if right.height >= DETAILS_MIN_RIGHT_H {
            let [history, details] =
                Layout::vertical([Constraint::Min(5), Constraint::Length(DETAILS_H)]).areas(right);
            draw_history(f, history, tab, th);
            draw_details(f, details, tab, th);
        } else {
            draw_history(f, right, tab, th);
        }
    } else {
        let [history, display] =
            Layout::vertical([Constraint::Min(3), Constraint::Length(DISPLAY_H)]).areas(body);
        draw_history(f, history, tab, th);
        draw_display(f, display, tab, th);
    }

    let (text, color) = match (&tab.status, &app.notice) {
        (Some((msg, ok)), _) => (format!(" {msg}"), if *ok { th.ok } else { th.bad }),
        (None, Some(notice)) => (format!(" {notice}"), th.warn),
        (None, None) if !pad_fits => (
            format!(
                " terminal pequeno: o teclado só aparece com {}+ colunas e {}+ linhas",
                PAD_W + RIGHT_MIN,
                DISPLAY_H + PAD_COMPACT_H + 3
            ),
            th.warn,
        ),
        (None, None) => (
            format!(" {} conta(s) nesta sessão", tab.history.len()),
            th.muted,
        ),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    let hints: &[(&str, &str)] = match tab.mode {
        Mode::Insert => &[
            ("⏎", "calcular"),
            ("↑↓", "histórico"),
            ("Esc", "teclas"),
            ("^Y", "copiar"),
            ("^U", "limpar linha"),
            ("^L", "limpar tudo"),
            ("?", "ajuda"),
        ],
        Mode::Keys => &[
            ("hjkl ←↑↓→", "mover"),
            ("⏎ espaço", "apertar"),
            ("i Tab", "digitar"),
            ("^Y", "copiar"),
            ("^U", "limpar linha"),
            ("Esc q", "início"),
            ("?", "ajuda"),
        ],
    };
    f.render_widget(Paragraph::new(key_hints(hints, th)), help);
}

/// The result as shown: grouped by thousands when it is a plain decimal.
fn shown(v: f64) -> String {
    group(&format_num(v))
}

fn draw_history(f: &mut Frame, area: Rect, tab: &CalcTab, th: &Theme) {
    let block = panel("resultados", th);
    let inner = block.inner(area);
    f.render_widget(block, area);
    if tab.history.is_empty() {
        f.render_widget(Paragraph::new(EMPTY_HELP).style(th.muted()), inner);
        return;
    }
    let width = inner.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    for entry in &tab.history {
        match &entry.result {
            Ok(v) => {
                let result = format!("= {}", shown(*v));
                let room = width.saturating_sub(result.chars().count() + 3);
                lines.push(Line::from(vec![
                    Span::styled(format!(" {}  ", fit(&entry.input, room)), th.text()),
                    Span::styled(result, th.bold(th.accent2)),
                ]));
            }
            Err(e) => {
                lines.push(Line::from(Span::styled(
                    format!(" {}", fit(&entry.input, width.saturating_sub(1))),
                    th.text(),
                )));
                lines.push(Line::from(Span::styled(
                    format!("   ✗ {e}"),
                    Style::default().fg(th.bad),
                )));
            }
        }
    }
    // the newest lines stay in view
    let skip = lines.len().saturating_sub(inner.height as usize);
    f.render_widget(Paragraph::new(lines.split_off(skip)), inner);
}

/// The line being typed, the mode it is in and the live result. The block cursor only shows while typing.
fn draw_display(f: &mut Frame, area: Rect, tab: &CalcTab, th: &Theme) {
    let typing = tab.mode == Mode::Insert;
    let block = panel_for(if typing { "INSERT" } else { "TECLAS" }, th, typing);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let chars: Vec<char> = tab.input.chars().collect();
    let cursor = tab.cursor.min(chars.len());
    let before: String = chars[..cursor].iter().collect();
    let at: String = chars.get(cursor).map_or(" ".to_string(), |c| c.to_string());
    let after: String = chars.iter().skip(cursor + 1).collect();
    let cursor_style = if typing {
        Style::default()
            .fg(th.text)
            .add_modifier(Modifier::REVERSED)
    } else {
        th.text()
    };
    let line = Line::from(vec![
        Span::styled(" ❯ ", th.bold(if typing { th.accent2 } else { th.muted })),
        Span::styled(before, th.text()),
        Span::styled(at, cursor_style),
        Span::styled(after, th.text()),
    ]);
    f.render_widget(Paragraph::new(line), inner);

    // live result of what is typed so far (nothing while the line is incomplete)
    if let Some(v) = tab.preview() {
        let text = format!("= {} ", shown(v));
        let w = text.chars().count() as u16;
        if inner.width > w + 12 {
            let rect = Rect {
                x: inner.x + inner.width - w,
                width: w,
                ..inner
            };
            f.render_widget(Paragraph::new(Span::styled(text, th.muted())), rect);
        }
    }
}

fn kind_color(kind: Kind, th: &Theme) -> Color {
    match kind {
        Kind::Digit => th.text,
        Kind::Op | Kind::Func => th.accent2,
        Kind::Edit => th.warn,
        Kind::Equals => th.accent,
    }
}

fn draw_pad(f: &mut Frame, area: Rect, tab: &CalcTab, th: &Theme) {
    let keys_mode = tab.mode == Mode::Keys;
    let block = panel_for("teclado", th, keys_mode);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let boxed = area.height >= PAD_BOXED_H;
    let key_h = if boxed { 3 } else { 1 };
    let lit = tab.lit();

    for (r, row) in PAD.iter().enumerate() {
        for (c, key) in row.iter().enumerate() {
            let rect = Rect {
                x: inner.x + c as u16 * KEY_W,
                y: inner.y + r as u16 * key_h,
                width: KEY_W,
                height: key_h,
            };
            let color = kind_color(key.kind, th);
            let is_lit = lit == Some((r, c));
            let under_cursor = keys_mode && tab.sel == (r, c);
            // a pressed key is filled with the accent; the cursor shows as a bright border and a lifted background
            let (fg, bg, border_color) = if is_lit {
                (Color::Black, Some(th.accent), th.accent)
            } else if under_cursor {
                (th.text, Some(th.selected_bg), th.accent)
            } else {
                (color, None, th.muted)
            };
            let mut style = Style::default().fg(fg);
            if let Some(bg) = bg {
                style = style.bg(bg);
            }
            if is_lit || under_cursor || key.kind == Kind::Equals {
                style = style.add_modifier(Modifier::BOLD);
            }
            if boxed {
                let block = Block::bordered()
                    .border_set(border::ROUNDED)
                    .border_style(style.fg(border_color))
                    .style(style);
                let label_area = block.inner(rect);
                f.render_widget(block, rect);
                f.render_widget(
                    Paragraph::new(key.label)
                        .alignment(Alignment::Center)
                        .style(style),
                    label_area,
                );
            } else {
                // compact: no borders, the label centered on a full-width cell so the highlight reads as a button
                f.render_widget(
                    Paragraph::new(key.label)
                        .alignment(Alignment::Center)
                        .style(style),
                    rect,
                );
            }
        }
    }
}

/// Last result in other bases (left) and the variables set with `x = ...` (right).
fn draw_details(f: &mut Frame, area: Rect, tab: &CalcTab, th: &Theme) {
    let block = panel("detalhes", th);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [bases, vars] =
        Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(inner);

    let row = |name: &str, value: String| {
        Line::from(vec![
            Span::styled(format!(" {name:<5}"), th.muted()),
            Span::styled(value, th.text()),
        ])
    };
    let room = (bases.width as usize).saturating_sub(6);
    let mut lines = vec![Line::from(Span::styled(
        " última resposta",
        th.bold(th.accent),
    ))];
    match tab.last_ok() {
        Some(v) => {
            lines.push(row("dec", fit(&shown(v), room).trim_end().to_string()));
            if let Some([hex, bin, oct]) = radix_views(v) {
                lines.push(row("hex", hex));
                lines.push(row("oct", oct));
                // binary can be long: cut it rather than wrap over the border
                lines.push(row("bin", fit(&bin, room).trim_end().to_string()));
            }
        }
        None => lines.push(Line::from(Span::styled(" nenhuma ainda", th.muted()))),
    }
    f.render_widget(Paragraph::new(lines), bases);

    let named = tab.named_vars();
    let shown_rows = (vars.height as usize).saturating_sub(1);
    let mut lines = vec![Line::from(Span::styled(" variáveis", th.bold(th.accent)))];
    if named.is_empty() {
        lines.push(Line::from(Span::styled(" x = 5 cria uma", th.muted())));
    }
    for (name, v) in named.iter().take(shown_rows) {
        lines.push(row(
            &fit(name, 4),
            fit(&shown(*v), (vars.width as usize).saturating_sub(6))
                .trim_end()
                .to_string(),
        ));
    }
    if named.len() > shown_rows && shown_rows > 0 {
        // the last visible row says how many did not fit
        let hidden = named.len() - (shown_rows - 1);
        lines.truncate(shown_rows);
        lines.push(Line::from(Span::styled(
            format!(" +{hidden} variáveis"),
            th.muted(),
        )));
    }
    f.render_widget(Paragraph::new(lines), vars);
}
