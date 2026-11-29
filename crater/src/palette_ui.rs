//! Drawing of the command palette (state and keys live in `palette`): a popup over whatever screen is up.

use crate::palette::{Palette, View};
use crate::ui::{fit, key_hints, spinner};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

const MAX_WIDTH: u16 = 78;
const MAX_ROWS: usize = 12;
/// Border, input, separator and footer.
const CHROME: u16 = 5;
/// Width of the group column and of the key hint at the right of a row.
const GROUP_WIDTH: usize = 12;
const HINT_WIDTH: usize = 4;

pub fn draw(f: &mut Frame, p: &Palette, th: &Theme) {
    let area = f.area();
    let width = MAX_WIDTH
        .min(area.width.saturating_sub(4))
        .max(area.width.min(24));
    let rows = p
        .results
        .len()
        .clamp(1, MAX_ROWS)
        .min(usize::from(area.height.saturating_sub(CHROME)).max(1));
    let height = (rows as u16 + CHROME).min(area.height);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + area.height.saturating_sub(height) / 5,
        width,
        height,
    );
    f.render_widget(Clear, rect);
    let block = Block::bordered()
        .title(Span::styled(" Buscar ", th.bold(th.accent2)))
        .border_style(Style::default().fg(th.accent));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let [input, sep, list, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    f.render_widget(Paragraph::new(input_line(p, th)), input);
    f.render_widget(
        Paragraph::new(Line::styled("─".repeat(usize::from(sep.width)), th.muted())),
        sep,
    );
    f.render_widget(
        Paragraph::new(rows_lines(
            p,
            usize::from(list.width),
            usize::from(list.height),
            th,
        )),
        list,
    );

    f.render_widget(Paragraph::new(footer_line(p, th)), footer);
}

/// Left: a copy note, or how many entries match. Right: the keys that work for what the list shows.
fn footer_line(p: &Palette, th: &Theme) -> Line<'static> {
    let mut spans = match (&p.note, p.view()) {
        (Some((text, ok)), _) => vec![Span::styled(
            format!(" {text}"),
            Style::default().fg(if *ok { th.ok } else { th.bad }),
        )],
        (None, View::Commands | View::Results) => vec![Span::styled(
            format!(" {}/{}", p.results.len(), p.shown().len()),
            th.muted(),
        )],
        (None, View::Loading | View::Failed(_)) => vec![],
    };
    spans.push(Span::raw(" "));
    let keys: &[(&str, &str)] = match p.view() {
        View::Commands => &[("↑↓", "mover"), ("⏎", "abrir"), ("Esc", "fechar")],
        _ => &[
            ("↑↓", "mover"),
            ("⏎", "abrir"),
            ("Ctrl+Y", "copiar"),
            ("Esc", "fechar"),
        ],
    };
    spans.extend(key_hints(keys, th).spans);
    Line::from(spans)
}

fn input_line(p: &Palette, th: &Theme) -> Line<'static> {
    let mut spans = vec![
        Span::styled(" / ", th.bold(th.accent2)),
        Span::styled(p.input.clone(), th.text()),
        Span::styled("▏", Style::default().fg(th.accent)),
    ];
    if p.input.is_empty() {
        spans.push(Span::styled(
            "buscar telas, ferramentas, sistemas…   AB# tarefas   @ PRs",
            th.muted(),
        ));
    }
    Line::from(spans)
}

/// The visible slice of the results, scrolled so the selected row is always in it.
fn window(selected: usize, total: usize, height: usize) -> std::ops::Range<usize> {
    let start = (selected + 1).saturating_sub(height);
    start..(start + height).min(total)
}

fn rows_lines(p: &Palette, width: usize, height: usize, th: &Theme) -> Vec<Line<'static>> {
    // the same loading line as the WTF panels: spinner and "carregando…"
    match p.view() {
        View::Loading => {
            return vec![Line::styled(
                format!("  {} carregando…", spinner()),
                th.muted(),
            )];
        }
        View::Failed(why) => {
            return vec![Line::styled(
                format!("  {why}"),
                Style::default().fg(th.bad),
            )];
        }
        View::Commands | View::Results => {}
    }
    if p.results.is_empty() {
        let text = match p.view() {
            View::Results => "  nada encontrado".to_string(),
            _ => format!("  nada encontrado para “{}”", p.input.trim()),
        };
        return vec![Line::styled(text, th.muted())];
    }
    let label_width = width.saturating_sub(GROUP_WIDTH + HINT_WIDTH + 4);
    window(p.selected, p.results.len(), height)
        .map(|pos| {
            let e = &p.shown()[p.results[pos]];
            let on = pos == p.selected;
            let base = if on { th.selected() } else { Style::default() };
            Line::from(vec![
                Span::styled(
                    format!(" {} ", if on { "▸" } else { " " }),
                    base.fg(th.accent),
                ),
                Span::styled(fit(&e.label, label_width), base.fg(th.text)),
                Span::styled(
                    format!(" {}", fit(&e.group, GROUP_WIDTH)),
                    base.fg(th.muted),
                ),
                Span::styled(format!(" {:>HINT_WIDTH$} ", e.hint), base.fg(th.accent2)),
            ])
        })
        .collect()
}

#[cfg(test)]
mod tests;
