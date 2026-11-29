//! Drawing of the shell popup (`shell.rs`).

use crate::shell::{self, Shell};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear};

pub fn draw(f: &mut Frame, shell: &Shell, th: &Theme) {
    let area = f.area();
    let popup = shell::rect(area);
    let title = format!(" bash · {} · {} ", shell.label, shell.cwd.display());
    let (border, hint) = if shell.focused {
        (
            th.accent,
            " Esc tira o foco · exit / Ctrl+D sai · Ctrl+\\ fecha ",
        )
    } else {
        (th.muted, " q / Esc fecha · Enter / Insert volta pro bash ")
    };
    let block = Block::bordered()
        .border_style(Style::default().fg(border))
        .title_top(Line::styled(title, th.bold(border)))
        .title_bottom(Line::styled(hint, th.muted()));
    f.render_widget(Clear, popup);
    f.render_widget(block, popup);
    let inner: Rect = shell::body(area);
    shell.term.render(f.buffer_mut(), inner);
    if shell.focused
        && let Some((x, y)) = shell.term.cursor()
        && x < inner.width
        && y < inner.height
    {
        f.set_cursor_position((inner.x + x, inner.y + y));
    }
}
