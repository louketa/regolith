//! Seção P-STATES do TUI: só desenha o `Report` de `model` (a GUI desenha o mesmo relatório em JSON).

use super::model::{Report, fmt_dur};
use crate::app::App;
use crate::ui::theme::Theme;
use crate::ui::widgets::{badge, panel, text_bar};
use crate::winpath;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

fn tone(th: &Theme, t: &str) -> Color {
    match t {
        "bad" => th.bad,
        "warn" => th.warn,
        _ => th.ok,
    }
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let r = app.pstate_report();
    let narrow = area.width < 90;
    let [left, right] = if narrow {
        [area, Rect::default()]
    } else {
        Layout::horizontal([Constraint::Percentage(52), Constraint::Min(30)]).areas(area)
    };
    let [p1, p2] = Layout::vertical([Constraint::Length(10), Constraint::Min(6)]).areas(left);
    draw_now(f, p1, app, &r);
    draw_ladder(f, p2, app, &r);
    if !narrow {
        let [p3, p4] = Layout::vertical([Constraint::Length(10), Constraint::Min(5)]).areas(right);
        draw_management(f, p3, app, &r);
        draw_transitions(f, p4, app, &r);
    }
}

fn kv<'a>(th: &Theme, k: &str, v: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{k:<12}"), th.muted()),
        Span::styled(v, th.text()),
    ])
}

fn draw_now(f: &mut Frame, area: Rect, app: &App, r: &Report) {
    let th = app.theme();
    let block = panel(&th, Some(1), "Agora", app.pstates_focus == 0);
    let mut lines = Vec::new();
    match &r.current {
        None => lines.push(Line::styled(
            "nvidia-smi não respondeu",
            Style::default().fg(th.bad),
        )),
        Some(c) => {
            let color = tone(&th, c.tone);
            lines.push(Line::from(vec![
                badge(&c.pstate, Color::Black, color),
                Span::raw("  "),
                Span::styled(c.title.to_uppercase(), th.bold(color)),
                Span::styled(format!("  há {}", fmt_dur(c.since_secs)), th.muted()),
            ]));
            if let Some(d) = &r.detail {
                lines.push(kv(
                    &th,
                    "Núcleo",
                    format!("{} / {} MHz", d.core, d.max_core),
                ));
                lines.push(kv(&th, "Memória", format!("{} / {} MHz", d.mem, d.max_mem)));
                lines.push(kv(&th, "Vídeo", format!("{} MHz", d.video)));
                lines.push(kv(
                    &th,
                    "Potência",
                    format!("{:.0} / {:.0} W", d.watts, d.power_limit),
                ));
                let active: Vec<&str> = r
                    .reasons
                    .iter()
                    .filter(|x| x.active)
                    .map(|x| x.label)
                    .collect();
                lines.push(kv(
                    &th,
                    "Driver",
                    if active.is_empty() {
                        "sem limite ativo".to_string()
                    } else {
                        active.join(", ")
                    },
                ));
            } else {
                lines.push(Line::styled("lendo detalhes…", th.muted()));
            }
        }
    }
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_ladder(f: &mut Frame, area: Rect, app: &App, r: &Report) {
    let th = app.theme();
    let title = format!("Degraus · acompanhando há {}", fmt_dur(r.tracked_secs));
    let block = panel(&th, Some(2), &title, app.pstates_focus == 1);
    let mut lines = Vec::new();
    for g in &r.ladder {
        let mark = if g.current { "▶" } else { " " };
        let color = if g.current { th.accent } else { th.text };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark} {:<3}", g.pstate), th.bold(color)),
            Span::styled(format!("{:<18}", g.title), Style::default().fg(color)),
            Span::styled(text_bar(g.share_pct, 14), Style::default().fg(th.accent)),
            Span::styled(
                format!(" {:>3}% {:>10}", g.share_pct, fmt_dur(g.secs)),
                th.text(),
            ),
        ]));
        let seen = match &g.observed {
            Some(o) => format!(
                "    visto: núcleo {}-{} · memória {}-{} MHz · ~{:.0} W",
                o.core_min, o.core_max, o.mem_min, o.mem_max, o.watts_avg
            ),
            None => format!("    {}", g.desc),
        };
        lines.push(Line::styled(seen, th.muted()));
    }
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_management(f: &mut Frame, area: Rect, app: &App, r: &Report) {
    let th = app.theme();
    let block = panel(&th, Some(3), "Quem manda", app.pstates_focus == 2);
    let m = &r.management;
    let onoff = |v: Option<bool>| match v {
        Some(true) => "ligado",
        Some(false) => "desligado",
        None => "—",
    };
    let mut lines = vec![
        Line::styled(m.explain.clone(), th.text()),
        kv(
            &th,
            "Modo",
            match m.mem_target {
                Some(mem) => format!("{} (memória {mem} MHz)", m.mode),
                None => "—".into(),
            },
        ),
        kv(&th, "Automático", onoff(m.auto).to_string()),
    ];
    if let Some(h) = &m.auto_hint {
        lines.push(Line::styled(format!("  {h} (estimado)"), th.muted()));
    }
    lines.push(kv(
        &th,
        "Teto",
        m.gpu_max.map_or("—".into(), |c| format!("{c} MHz")),
    ));
    lines.push(kv(&th, "Retomada", onoff(m.resume).to_string()));
    lines.push(kv(&th, "Proteção", onoff(m.protected).to_string()));
    f.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_transitions(f: &mut Frame, area: Rect, app: &App, r: &Report) {
    let th = app.theme();
    let block = panel(&th, Some(4), "Trocas recentes", app.pstates_focus == 3);
    let now = winpath::epoch_now();
    let lines: Vec<Line> = if r.transitions.is_empty() {
        vec![Line::styled(
            "nenhuma troca desde que o app abriu",
            th.muted(),
        )]
    } else {
        r.transitions
            .iter()
            .map(|t| {
                Line::from(vec![
                    Span::styled(format!("há {:<9}", fmt_dur(now - t.at)), th.muted()),
                    Span::styled(format!("{} → {}", t.from, t.to), th.bold(th.accent)),
                    Span::styled(
                        format!("   núcleo {} · memória {} MHz", t.core, t.mem),
                        th.text(),
                    ),
                ])
            })
            .collect()
    };
    f.render_widget(Paragraph::new(lines).block(block), area);
}
