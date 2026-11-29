//! Drawing of the DAILY tab (state lives in `daily_tab`): what was collected on the left, the daily on the right.

use crate::app::App;
use crate::daily_src::Context;
use crate::daily_tab::DailyTab;
use crate::ui::{fit, key_hints, panel, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

const EMPTY_DAILY: &str = "  Ainda não tem daily de hoje.\n\n  Aperte g para gerar com o claude (conta work) a partir do que foi coletado ao lado.";

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let tab = &app.daily;
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);
    draw_body(f, body, tab, th);

    let (text, color) = match (&tab.status, &tab.ctx) {
        (Some((msg, ok)), _) => (format!(" {msg}"), if *ok { th.ok } else { th.bad }),
        (None, Some(ctx)) => (format!(" {}", summary(ctx)), th.muted),
        (None, None) => (String::new(), th.muted),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    f.render_widget(
        Paragraph::new(key_hints(
            &[
                ("g", "gerar"),
                ("y", "copiar"),
                ("r", "recoletar"),
                ("j/k", "rolar"),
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

fn summary(ctx: &Context) -> String {
    format!(
        "{} commit(s) · {} work item(ns) mexido(s) · {} em aberto · {} PR(s)",
        ctx.commits.len(),
        ctx.changed.len(),
        ctx.open.len(),
        ctx.prs.len()
    )
}

pub fn draw_body(f: &mut Frame, area: Rect, tab: &DailyTab, th: &Theme) {
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(42), Constraint::Percentage(58)]).areas(area);

    let title = match &tab.ctx {
        Some(ctx) => format!("Contexto · desde {}", ctx.since),
        None => "Contexto".to_string(),
    };
    let lines = match &tab.ctx {
        Some(ctx) => context_lines(
            ctx,
            usize::from(left.width.saturating_sub(4)),
            usize::from(left.height.saturating_sub(2)),
            th,
        ),
        None => vec![Line::styled(
            "  coletando commits e work items…",
            th.muted(),
        )],
    };
    // wrap so a long warning keeps its fix ("rode: az login"); commit/item lines are already cut with an ellipsis
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(&title, th)),
        left,
    );

    let title = match (tab.generating(), tab.collecting()) {
        (true, _) => "Daily · gerando com o claude…",
        (_, true) => "Daily · coletando…",
        _ => "Daily",
    };
    let (text, style) = match &tab.text {
        Some(text) => (text.clone(), th.text()),
        None => (EMPTY_DAILY.to_string(), th.muted()),
    };
    let scroll = u16::try_from(tab.scroll).unwrap_or(u16::MAX);
    f.render_widget(
        Paragraph::new(text)
            .style(style)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0))
            .block(panel(title, th)),
        right,
    );
}

type Rows = Vec<(String, String)>;

/// Lines left for the warnings (they wrap, so they get up to two each), kept apart from the section budget.
fn warning_height(ctx: &Context) -> usize {
    if ctx.warnings.is_empty() {
        0
    } else {
        1 + ctx.warnings.len().min(3) * 2
    }
}

/// The collected data as sections that fit `height` lines: a long section keeps its first rows and ends with
/// `… +N`, so the ones below it (work items, open items, warnings) never scroll out of sight.
fn context_lines(ctx: &Context, width: usize, height: usize, th: &Theme) -> Vec<Line<'static>> {
    let items = |list: &[crate::home_src::azdo::WorkItem]| -> Rows {
        list.iter()
            .map(|w| (format!("#{} {}", w.id, w.state), w.title.clone()))
            .collect()
    };
    let mut sections: Vec<(String, Rows)> = vec![
        (
            format!("Commits ({})", ctx.commits.len()),
            ctx.commits
                .iter()
                .map(|c| (c.repo.clone(), c.subject.clone()))
                .collect(),
        ),
        (
            format!("Work items que mexi ({})", ctx.changed.len()),
            items(&ctx.changed),
        ),
        (
            format!("Em aberto para mim ({})", ctx.open.len()),
            items(&ctx.open),
        ),
    ];
    if !ctx.prs.is_empty() {
        sections.push((
            format!("Pull requests ({})", ctx.prs.len()),
            ctx.prs
                .iter()
                .map(|p| (format!("{} {}", p.repo, p.state), p.title.clone()))
                .collect(),
        ));
    }

    // headings and the blank line between sections come first; the rest is shared, each section taking at
    // most its share of what is left (so a short section hands its unused rows to the ones after it)
    let overhead = sections.len() * 2 - 1;
    let mut budget = height.saturating_sub(overhead + warning_height(ctx));
    let mut left = sections.len();
    let mut out: Vec<Line<'static>> = Vec::new();
    for (title, rows) in sections {
        if !out.is_empty() {
            out.push(Line::raw(""));
        }
        out.push(Line::styled(title, th.bold(th.accent2)));
        let take = (budget / left).max(2);
        let cut = rows.len() > take;
        let shown = if cut { take - 1 } else { rows.len() };
        for (tag, text) in rows.iter().take(shown) {
            let used = tag.chars().count() + 3;
            out.push(Line::from(vec![
                Span::styled(format!("  {tag} "), th.muted()),
                Span::styled(
                    fit(text, width.saturating_sub(used)).trim_end().to_string(),
                    th.text(),
                ),
            ]));
        }
        if cut {
            out.push(Line::styled(
                format!("  … +{}", rows.len() - shown),
                th.muted(),
            ));
        }
        budget = budget.saturating_sub(shown + usize::from(cut));
        left -= 1;
    }
    if !ctx.warnings.is_empty() {
        out.push(Line::raw(""));
        out.extend(
            ctx.warnings
                .iter()
                .map(|w| Line::styled(format!("  ⚠ {w}"), Style::default().fg(th.warn))),
        );
    }
    out
}

#[cfg(test)]
mod tests;
