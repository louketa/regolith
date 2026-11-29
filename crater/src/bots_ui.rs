//! Drawing of the Bots panel of the Systems tab (state lives in `bots_tab`).

use crate::app::App;
use crate::bots_tab::{BotsTab, JobRow, Level, ago, now_secs, parse_iso};
use crate::ui::{error_404, key_hints, panel_for};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

/// The panel under the systems list: the environment/worker line, then the current level.
pub fn draw_panel(f: &mut Frame, area: Rect, app: &App, th: &Theme, focused: bool) {
    let [worker, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).areas(area);
    let now = now_secs();
    f.render_widget(Paragraph::new(header(&app.bots, now, th)), worker);
    draw_body(f, body, &app.bots, th, now, focused);
}

/// The bottom line while the panel has the focus: a confirmation, a status or an error, else the keys.
pub fn footer(tab: &BotsTab, th: &Theme) -> Line<'static> {
    let status = if let Some(job) = tab.confirm {
        Some((format!(" Cancelar o job #{job}? [y/n]"), th.warn))
    } else if let Some((msg, ok)) = &tab.status {
        Some((format!(" {msg}"), if *ok { th.ok } else { th.bad }))
    } else if tab.shows_error() {
        None
    } else {
        tab.error
            .as_ref()
            .map(|err| (format!(" erro ao atualizar: {err}"), th.bad))
    };
    match status {
        Some((text, color)) => Line::styled(text, Style::default().fg(color)),
        None => hints(tab, th),
    }
}

/// "ambiente: prod · lojinha.site" plus the worker state when data is shown.
fn header(tab: &BotsTab, now: i64, th: &Theme) -> Line<'static> {
    let host = if tab.host.is_empty() {
        String::new()
    } else {
        format!(" · {}", tab.host)
    };
    let mut spans = vec![Span::styled(
        format!(" ambiente: {}{host}", tab.env_name),
        th.bold(th.text),
    )];
    if tab.setup.is_none() {
        let (line, online) = tab.worker_line(now);
        let (dot, color) = if online {
            ("●", th.ok)
        } else {
            ("○", th.muted)
        };
        spans.push(Span::styled("   │   ", th.muted()));
        spans.push(Span::styled(
            format!("{dot} {line}"),
            Style::default().fg(color),
        ));
    }
    Line::from(spans)
}

fn hints(tab: &BotsTab, th: &Theme) -> Line<'static> {
    let mut h: Vec<(&str, &str)> = match (tab.setup.is_some(), tab.level) {
        _ if tab.shows_error() => vec![(
            "⏎",
            if tab.error_open {
                "ocultar mensagem"
            } else {
                "mensagem original"
            },
        )],
        (true, _) => vec![],
        (_, Level::Projects) => vec![("j/k", "mover"), ("⏎", "abrir projeto"), ("r", "atualizar")],
        (_, Level::Bots) => vec![
            ("j/k", "mover"),
            ("⏎/espaço", "ligar/desligar"),
            ("J", "jobs"),
            ("e", "job echo"),
            ("r", "atualizar"),
            ("Esc/h", "projetos"),
        ],
        (_, Level::Jobs) => vec![
            ("j/k", "mover"),
            ("⏎", "detalhe"),
            ("c", "cancelar"),
            ("e", "job echo"),
            ("r", "atualizar"),
            ("Esc/h", "bots"),
        ],
        (_, Level::Detail) => vec![("Esc/h", "voltar")],
    };
    if tab.can_switch {
        h.push(("E", "ambiente"));
    }
    h.extend([("Tab", "sistemas"), ("[ ]", "aba"), ("q", "sair")]);
    key_hints(&h, th)
}

fn muted_dot(on: bool, th: &Theme) -> Span<'static> {
    if on {
        Span::styled("● ", Style::default().fg(th.ok))
    } else {
        Span::styled("○ ", th.muted())
    }
}

fn job_style(status: &str, th: &Theme) -> (&'static str, ratatui::style::Color) {
    match status {
        "ok" => ("●", th.ok),
        "failed" => ("✗", th.bad),
        "running" => ("◐", th.warn),
        _ => ("○", th.muted),
    }
}

fn job_line(j: &JobRow, now: i64, th: &Theme) -> Line<'static> {
    let (dot, color) = job_style(&j.status, th);
    let when = j
        .created_at
        .as_deref()
        .and_then(parse_iso)
        .map_or(String::new(), |t| ago(now - t));
    let mut spans = vec![
        Span::styled(format!("  {dot} "), Style::default().fg(color)),
        Span::styled(format!("#{:<5}", j.id), th.muted()),
        Span::styled(format!(" {:<20}", j.kind), th.text()),
        Span::styled(format!(" {:<10}", j.status), Style::default().fg(color)),
        Span::styled(format!(" {when:<10}"), th.muted()),
    ];
    if let Some(e) = &j.error {
        spans.push(Span::styled(
            format!(" {}", e.lines().next().unwrap_or("")),
            Style::default().fg(th.bad),
        ));
    }
    Line::from(spans)
}

/// The panel under the tab strip; a separate function so it can be rendered in tests.
pub fn draw_body(f: &mut Frame, area: Rect, tab: &BotsTab, th: &Theme, now: i64, focused: bool) {
    if let Some(lines) = &tab.setup {
        if tab.setup_error {
            return error_404(
                f,
                area,
                panel_for("BOTS", th, focused),
                lines,
                tab.error_open,
                th,
            );
        }
        let lines: Vec<Line> = lines
            .iter()
            .map(|l| Line::styled(l.clone(), th.text()))
            .collect();
        f.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(panel_for("BOTS", th, focused)),
            area,
        );
        return;
    }
    if !tab.loaded {
        let Some(e) = &tab.error else {
            f.render_widget(
                Paragraph::new("carregando...")
                    .style(Style::default().fg(th.muted))
                    .block(panel_for("BOTS", th, focused)),
                area,
            );
            return;
        };
        return error_404(
            f,
            area,
            panel_for("BOTS", th, focused),
            &[format!("erro: {e}")],
            tab.error_open,
            th,
        );
    }
    let loading = if tab.loading() { " (atualizando)" } else { "" };
    let (title, items, selected): (String, Vec<ListItem>, usize) = match tab.level {
        Level::Projects => {
            let items = tab
                .projects
                .iter()
                .map(|p| {
                    let (on, total) = tab.counts(p.id);
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("  {:<28}", p.name), th.text()),
                        Span::styled(format!("{total} bots · {on} ligados"), th.muted()),
                    ]))
                })
                .collect();
            (format!("Projetos{loading}"), items, tab.sel_project)
        }
        Level::Bots => {
            let items = tab
                .project_bots()
                .iter()
                .map(|b| {
                    let (state, color) = if b.enabled {
                        ("ligado", th.ok)
                    } else {
                        ("desligado", th.muted)
                    };
                    ListItem::new(Line::from(vec![
                        Span::raw("  "),
                        muted_dot(b.enabled, th),
                        Span::styled(format!("{:<24}", b.name), th.text()),
                        Span::styled(format!("{:<12}", b.kind), th.muted()),
                        Span::styled(format!("{state:<11}"), Style::default().fg(color)),
                        Span::styled(format!("{} pendentes", b.pending), th.muted()),
                    ]))
                })
                .collect();
            let name = tab
                .current_project()
                .map_or(String::new(), |p| p.name.clone());
            (format!("Bots de {name}{loading}"), items, tab.sel_bot)
        }
        Level::Jobs | Level::Detail => {
            let bot = tab.current_bot().map_or(String::new(), |b| b.name.clone());
            if tab.level == Level::Detail {
                return draw_detail(f, area, tab, th, now, focused);
            }
            let items: Vec<ListItem> = match &tab.jobs {
                None => vec![ListItem::new(Line::styled("  carregando...", th.muted()))],
                Some(j) if j.is_empty() => {
                    vec![ListItem::new(Line::styled("  (nenhum job)", th.muted()))]
                }
                Some(j) => j
                    .iter()
                    .map(|r| ListItem::new(job_line(r, now, th)))
                    .collect(),
            };
            (format!("Jobs de {bot}{loading}"), items, tab.sel_job)
        }
    };
    let empty = items.is_empty();
    let mut state = ListState::default().with_selected((!empty).then_some(selected));
    let items = if empty {
        vec![ListItem::new(Line::styled("  (vazio)", th.muted()))]
    } else {
        items
    };
    f.render_stateful_widget(
        List::new(items)
            .block(panel_for(&title, th, focused))
            .highlight_style(th.selected()),
        area,
        &mut state,
    );
}

fn draw_detail(f: &mut Frame, area: Rect, tab: &BotsTab, th: &Theme, now: i64, focused: bool) {
    let block = panel_for("Job", th, focused);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some(d) = &tab.detail else {
        f.render_widget(Paragraph::new("carregando...").style(th.muted()), inner);
        return;
    };
    let (dot, color) = job_style(&d.row.status, th);
    let when = d
        .row
        .created_at
        .as_deref()
        .and_then(parse_iso)
        .map_or("?".to_string(), |t| ago(now - t));
    let label = |k: &str, v: String, c| {
        Line::from(vec![
            Span::styled(format!("{k}: "), th.muted()),
            Span::styled(v, Style::default().fg(c)),
        ])
    };
    let mut lines = vec![
        Line::from(vec![Span::styled(
            format!("{dot} #{} {}", d.row.id, d.row.kind),
            th.bold(color),
        )]),
        label("status", d.row.status.clone(), color),
        label("criado", when, th.text),
        label("tentativas", d.attempts.to_string(), th.text),
        label(
            "worker",
            d.worker_id.clone().unwrap_or_else(|| "-".into()),
            th.text,
        ),
        label("payload", d.payload.to_string(), th.text),
        label("result", d.result.to_string(), th.text),
    ];
    if let Some(e) = &d.row.error {
        lines.push(label("erro", e.clone(), th.bad));
    }
    lines.push(Line::styled("log:", th.muted()));
    let room = (inner.height as usize).saturating_sub(lines.len());
    let skip = d.log_tail.len().saturating_sub(room);
    lines.extend(
        d.log_tail
            .iter()
            .skip(skip)
            .map(|l| Line::styled(format!("  {l}"), th.text())),
    );
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

#[cfg(test)]
mod tests;
