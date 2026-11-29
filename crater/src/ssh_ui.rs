//! Drawing of the SSH tab (state lives in `ssh_tab`).

use crate::app::App;
use crate::ui::{fit, key_hints, panel, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

/// Room for the connection name before its description.
const NAME_WIDTH: usize = 26;

const EMPTY_HELP: &str = "  Nenhuma conexão ainda. Crie ~/.config/regolith/ssh.toml, uma seção por servidor:\n\n  [meu-servidor]\n  name = \"Meu servidor\"\n  description = \"usuario@host\"\n  args = [\"-i\", \"~/chave.pem\", \"usuario@host\"]\n\n  Os args vão para o ssh do jeito que estão. Depois aperte r para reler.";

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let tab = &app.ssh;
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    if tab.entries.is_empty() {
        let (text, style) = match &tab.error {
            Some(e) => (format!("  {e}"), Style::default().fg(th.bad)),
            None => (EMPTY_HELP.to_string(), th.muted()),
        };
        f.render_widget(
            Paragraph::new(text).style(style).block(panel("SSH", th)),
            body,
        );
    } else {
        let items: Vec<ListItem> = tab
            .entries
            .iter()
            .map(|e| {
                let what = if e.description.is_empty() {
                    format!("ssh {}", e.args.last().map(String::as_str).unwrap_or(""))
                } else {
                    e.description.clone()
                };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!(" {}  ", fit(&e.name, NAME_WIDTH)),
                        th.bold(th.accent2),
                    ),
                    Span::styled(what, th.muted()),
                ]))
            })
            .collect();
        let mut state = ListState::default().with_selected(Some(tab.selected));
        f.render_stateful_widget(
            List::new(items)
                .block(panel("SSH", th))
                .highlight_style(th.selected()),
            body,
            &mut state,
        );
    }

    // a connection that could not open (e.g. `ssh` missing) says why here
    let (text, color) = match &app.notice {
        Some(notice) => (format!(" {notice}"), th.warn),
        None => (format!(" {} conexão(ões)", tab.entries.len()), th.muted),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    f.render_widget(
        Paragraph::new(key_hints(
            &[
                ("j/k", "mover"),
                ("⏎", "abrir"),
                ("r", "reler"),
                ("s", "sistemas"),
                ("H", "início"),
                ("[ ]", "aba"),
                ("q", "sair"),
            ],
            th,
        )),
        help,
    );
}
