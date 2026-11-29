use super::theme::Theme;
use ratatui::{
    style::{Color, Modifier, Style},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders},
};

/// Painel estilo lazygit: borda arredondada, título embutido `[n]─ Nome`, foco colorido.
pub fn panel<'a>(theme: &Theme, index: Option<usize>, title: &str, focused: bool) -> Block<'a> {
    let border_color = if focused { theme.accent } else { theme.muted };
    let mut spans = vec![Span::raw(" ")];
    if let Some(i) = index {
        spans.push(Span::styled(
            format!("[{i}]"),
            Style::default().fg(theme.accent2),
        ));
        spans.push(Span::styled("─ ", Style::default().fg(border_color)));
    }
    let title_style = if focused {
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.text)
    };
    spans.push(Span::styled(title.to_string(), title_style));
    spans.push(Span::raw(" "));
    panel_line(theme, Line::from(spans), focused)
}

/// Igual a `panel`, mas com o título já montado (ex.: com status colorido no fim).
pub fn panel_line<'a>(theme: &Theme, title: Line<'a>, focused: bool) -> Block<'a> {
    let border_color = if focused { theme.accent } else { theme.muted };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_set(border::ROUNDED)
        .border_style(Style::default().fg(border_color))
        .title(title)
}

/// Barra de progresso em texto: `█████░░░░░`.
pub fn text_bar(pct: i32, width: usize) -> String {
    let filled = ((pct.clamp(0, 100) as usize) * width + 50) / 100;
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

pub fn badge(text: &str, fg: Color, bg: Color) -> Span<'static> {
    Span::styled(
        format!(" {text} "),
        Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_scales() {
        assert_eq!(text_bar(0, 10), "░░░░░░░░░░");
        assert_eq!(text_bar(100, 10), "██████████");
        assert_eq!(text_bar(50, 10).chars().filter(|c| *c == '█').count(), 5);
        assert_eq!(text_bar(250, 4), "████");
    }
}
