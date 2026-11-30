//! Desenho da aba CRIAR (o estado fica em `studio.rs`).

use crate::app::App;
use crate::studio::{Level, Studio};
use crate::ui::{key_hints, panel, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use regolith_core::confedit::KINDS;

fn marker(on: bool, th: &Theme) -> Span<'static> {
    Span::styled(if on { "▌ " } else { "  " }, Style::default().fg(th.accent))
}

fn bold(on: bool) -> Style {
    Style::default().add_modifier(if on {
        Modifier::BOLD
    } else {
        Modifier::empty()
    })
}

/// Lista com o cursor sempre visível.
fn list(
    f: &mut Frame,
    area: Rect,
    title: &str,
    lines: Vec<Line<'static>>,
    selected: usize,
    th: &Theme,
) {
    let height = usize::from(area.height.saturating_sub(2));
    let offset = (selected + 1).saturating_sub(height) as u16;
    f.render_widget(
        Paragraph::new(lines)
            .scroll((offset, 0))
            .block(panel(title, th)),
        area,
    );
}

fn typing(f: &mut Frame, area: Rect, s: &Studio, th: &Theme) {
    let Some(t) = &s.typing else { return };
    let field = s.current_kind().fields[s.field];
    let before: String = t.text[..t.cursor].iter().collect();
    let row = before.matches('\n').count();
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |l| Span::raw(l.to_string()).width());
    let text: String = t.text.iter().collect();
    let height = usize::from(area.height.saturating_sub(2));
    let width = usize::from(area.width.saturating_sub(2));
    let offset = (row + 1).saturating_sub(height);
    let across = (column + 1).saturating_sub(width);
    let lines: Vec<Line> = text
        .split('\n')
        .map(|l| Line::from(l.to_string()))
        .collect();
    f.render_widget(
        Paragraph::new(lines)
            .scroll((offset as u16, across as u16))
            .block(panel(field.label, th)),
        area,
    );
    if height > 0 && width > 0 {
        f.set_cursor_position((
            area.x + 1 + (column - across) as u16,
            area.y + 1 + (row - offset) as u16,
        ));
    }
}

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let s = &app.studio;
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    let [kinds, main] =
        Layout::horizontal([Constraint::Length(18), Constraint::Min(20)]).areas(body);
    let lines = KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| {
            Line::from(vec![
                marker(i == s.kind, th),
                Span::styled(k.label, bold(i == s.kind)),
            ])
        })
        .collect();
    list(f, kinds, "Criar", lines, s.kind, th);
    let kind = s.current_kind();
    let muted = Style::default().fg(th.muted);

    let keys: &[(&str, &str)] = match s.level {
        _ if s.typing.as_ref().is_some_and(|t| t.multiline) => &[
            ("Ctrl+S", "ok"),
            ("Enter", "nova linha"),
            ("Esc", "cancelar"),
        ],
        _ if s.typing.is_some() => &[("Enter", "ok"), ("Esc", "cancelar")],
        Level::Kinds => &[("j/k", "mover"), ("Enter", "abrir")],
        Level::Items if kind.ordered => &[
            ("Enter", "editar"),
            ("n", "novo"),
            ("d", "apagar"),
            ("J/K", "ordem"),
            ("Esc", "voltar"),
        ],
        Level::Items if kind.create => &[
            ("Enter", "editar"),
            ("n", "novo"),
            ("d", "apagar"),
            ("Esc", "voltar"),
        ],
        Level::Items => &[("Enter", "editar"), ("Esc", "voltar")],
        Level::Form => &[
            ("j/k", "campo"),
            ("Enter", "alterar"),
            ("s", "salvar"),
            ("Esc", "voltar"),
        ],
    };

    match s.level {
        Level::Kinds => f.render_widget(
            Paragraph::new(format!("{}\n\nEnter abre.", kind.help))
                .style(muted)
                .wrap(Wrap { trim: false })
                .block(panel(kind.label, th)),
            main,
        ),
        Level::Items => {
            // sistemas vêm ordenados: um título quando muda o grupo e outro quando muda o modo
            let mut lines: Vec<Line> = Vec::new();
            let (mut group, mut mode, mut selected) = ("", "", 0);
            for (i, e) in s.items.iter().enumerate() {
                if !e.group.is_empty() {
                    if e.group != group {
                        (group, mode) = (&e.group, "");
                        lines.push(Line::from(Span::styled(
                            format!(" {}", e.group),
                            Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
                        )));
                    }
                    if e.mode != mode {
                        mode = &e.mode;
                        lines.push(Line::from(Span::styled(format!("   {}", e.mode), muted)));
                    }
                }
                if i == s.item {
                    selected = lines.len();
                }
                let indent = if e.group.is_empty() { "" } else { "   " };
                lines.push(Line::from(vec![
                    marker(i == s.item, th),
                    Span::styled(
                        format!("{:<34}", format!("{indent}{}", e.label)),
                        bold(i == s.item),
                    ),
                    Span::styled(e.sub.clone(), muted),
                ]));
            }
            if lines.is_empty() {
                lines.push(Line::from(Span::styled(
                    "  nada aqui ainda: n cria o primeiro",
                    muted,
                )));
            }
            list(f, main, kind.label, lines, selected, th);
        }
        Level::Form if s.typing.is_some() => typing(f, main, s, th),
        Level::Form => {
            let mut lines = Vec::new();
            for (i, field) in kind.fields.iter().enumerate() {
                let value = s.text(field.key);
                let count = value.lines().count();
                let mut shown = value.lines().next().unwrap_or("—").to_string();
                if count > 1 {
                    shown.push_str(&format!("  (+{} linhas)", count - 1));
                }
                let star = if field.required { " *" } else { "" };
                lines.push(Line::from(vec![
                    marker(i == s.field, th),
                    Span::styled(
                        format!("{:<34}", format!("{}{star}", field.label)),
                        bold(i == s.field),
                    ),
                    Span::styled(shown, Style::default().fg(th.ok)),
                ]));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!("  {}", kind.fields[s.field].help),
                muted,
            )));
            let title = if s.id.is_empty() {
                "Novo"
            } else {
                s.id.as_str()
            };
            list(f, main, title, lines, s.field, th);
        }
    }

    if let Some((msg, ok)) = &s.status {
        f.render_widget(
            Paragraph::new(format!(" {msg}")).style(Style::default().fg(if *ok {
                th.ok
            } else {
                th.bad
            })),
            status,
        );
    }
    f.render_widget(Paragraph::new(key_hints(keys, th)), help);
}
