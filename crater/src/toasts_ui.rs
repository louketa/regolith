//! Desenho da aba AVISOS (estado em `toasts_tab`).

use crate::app::App;
use crate::toasts_tab::Pane;
use crate::ui::{fit, key_hints, panel, panel_for, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use regolith_core::toasts::{self, FIELDS, Live};

const BAR: usize = 20;

// Font Awesome (Nerd Font), como o resto do hub
const ICON_OK: &str = "\u{f058}";
const ICON_WARN: &str = "\u{f071}";
const ICON_ERR: &str = "\u{f057}";
const ICON_WORK: &str = "\u{f110}";

/// `▰▰▰▱▱▱` com `pct` preenchido.
pub(crate) fn bar(pct: u8) -> String {
    let full = (pct as usize * BAR).div_ceil(100).min(BAR);
    format!("{}{}", "▰".repeat(full), "▱".repeat(BAR - full))
}

fn agent_lines(l: &Live, now: f64, th: &Theme) -> Vec<Line<'static>> {
    let (icon, color) = match l.state() {
        "trabalhando" => (ICON_WORK, th.accent2),
        "esperando" => (ICON_WARN, th.warn),
        _ => (ICON_OK, th.ok),
    };
    let mut head = vec![
        Span::styled(format!(" {icon} {} ", fit(&l.project, 22)), th.bold(color)),
        Span::styled(format!("{:<12}", l.state()), Style::default().fg(color)),
    ];
    match l.percent() {
        Some(p) => {
            let (done, total) = l.progress();
            head.push(Span::styled(bar(p), Style::default().fg(color)));
            head.push(Span::styled(
                format!(" {p:>3}%  {done}/{total} tarefas, faltam {}", total - done),
                th.text(),
            ));
        }
        None => head.push(Span::styled("sem lista de tarefas", th.muted())),
    }
    head.push(Span::styled(
        format!("  \u{f017} {}", toasts::fmt_dur(l.elapsed(now))),
        th.muted(),
    ));
    let what = if !l.current.is_empty() {
        &l.current
    } else {
        &l.activity
    };
    let mut out = vec![Line::from(head)];
    if l.running && !what.is_empty() {
        out.push(Line::styled(format!("     ▸ {what}"), th.muted()));
    }
    out
}

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let t = &app.toasts;
    let [strip_area, agents, lower, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length((t.live.len() as u16 * 2).clamp(1, 12) + 2),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    let now = toasts::now();
    let lines: Vec<Line> = if t.live.is_empty() {
        vec![Line::styled(
            " nenhum agente registrado ainda (o hook cc-toast.py grava aqui)",
            th.muted(),
        )]
    } else {
        t.live
            .iter()
            .flat_map(|l| agent_lines(l, now, th))
            .collect()
    };
    let working = t.live.iter().filter(|l| l.running).count();
    f.render_widget(
        Paragraph::new(lines).block(panel(&format!("AGENTES · {working} trabalhando"), th)),
        agents,
    );

    let [hist_area, cfg_area] =
        Layout::horizontal([Constraint::Percentage(62), Constraint::Percentage(38)]).areas(lower);
    let width = hist_area.width.saturating_sub(4) as usize;
    let items: Vec<ListItem> = t
        .history
        .iter()
        .map(|s| {
            let (icon, color) = match s.kind.as_str() {
                "atencao" => (ICON_WARN, th.warn),
                "erro" => (ICON_ERR, th.bad),
                _ => (ICON_OK, th.ok),
            };
            let body = s.body.lines().next().unwrap_or("");
            let head = format!(" {icon} {}  {} · ", toasts::clock(s.ts), s.title);
            let rest = width.saturating_sub(head.chars().count());
            ListItem::new(Line::from(vec![
                Span::styled(head, th.bold(color)),
                Span::styled(fit(body, rest), th.muted()),
            ]))
        })
        .collect();
    let hist_block = panel_for(
        &format!("HISTÓRICO · {}", t.history.len()),
        th,
        t.pane == Pane::History,
    );
    if items.is_empty() {
        f.render_widget(
            Paragraph::new(" nenhum aviso enviado ainda")
                .style(th.muted())
                .block(hist_block),
            hist_area,
        );
    } else {
        let mut state = ListState::default().with_selected(Some(t.hist_sel));
        f.render_stateful_widget(
            List::new(items)
                .block(hist_block)
                .highlight_style(th.selected()),
            hist_area,
            &mut state,
        );
    }

    let cfg_items: Vec<ListItem> = FIELDS
        .iter()
        .map(|fl| {
            let v = t.cfg.show(fl.key);
            let color = match t.cfg.flag(fl.key) {
                Some(true) => th.ok,
                Some(false) => th.bad,
                None => th.accent2,
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {} ", fit(fl.label, 34)), th.text()),
                Span::styled(v, th.bold(color)),
            ]))
        })
        .collect();
    let mut state =
        ListState::default().with_selected((t.pane == Pane::Config).then_some(t.cfg_sel));
    f.render_stateful_widget(
        List::new(cfg_items)
            .block(panel_for("CONFIG DOS TOASTS", th, t.pane == Pane::Config))
            .highlight_style(th.selected()),
        cfg_area,
        &mut state,
    );

    let (text, color) = match t.notice.as_ref().or(app.notice.as_ref()) {
        Some(n) => (format!(" {n}"), th.warn),
        None => (
            format!(
                " toasts {} · ⏎ reabre o aviso selecionado",
                if t.cfg.ativo { "ligados" } else { "desligados" }
            ),
            th.muted,
        ),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    let hints: &[(&str, &str)] = match t.pane {
        Pane::History => &[
            ("Tab", "config"),
            ("j/k", "mover"),
            ("⏎", "reabrir toast"),
            ("X", "limpar"),
            ("r", "reler"),
            ("H", "início"),
            ("[ ]", "aba"),
            ("q", "sair"),
        ],
        Pane::Config => &[
            ("Tab", "histórico"),
            ("j/k", "mover"),
            ("⏎ espaço", "alternar"),
            ("h/l", "- / +"),
            ("H", "início"),
            ("[ ]", "aba"),
            ("q", "sair"),
        ],
    };
    f.render_widget(Paragraph::new(key_hints(hints, th)), help);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_fills_by_percent() {
        assert_eq!(bar(0), "▱".repeat(BAR));
        assert_eq!(bar(100), "▰".repeat(BAR));
        assert_eq!(bar(50).chars().filter(|c| *c == '▰').count(), BAR / 2);
    }
}
