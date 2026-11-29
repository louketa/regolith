use super::state::{JobView, Phase, duration, eta_secs, fmt_dur, vram_conflict};
use crate::app::App;
use crate::ui::widgets::{badge, panel, text_bar};
use crate::winpath;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    symbols,
    text::{Line, Span},
    widgets::{Axis, Chart, Dataset, GraphType, List, ListItem, ListState, Paragraph},
};

/// Tira o prefixo de marca/slug mais comprido que cabe (`oxid-moon/gpu-vram`).
fn title_of(v: &JobView) -> String {
    format!("{}/{}", v.job.brand, v.job.slug)
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "render" => "RENDER",
        "audio" => "ÁUDIO",
        "voz" => "VOZ",
        "previa" => "PRÉVIA",
        _ => "JOB",
    }
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    if let Some(id) = &app.renders_detail {
        draw_detail(f, area, app, id);
        return;
    }
    let narrow = area.width < 90;
    let [left, right] = if narrow {
        [area, Rect::default()]
    } else {
        Layout::horizontal([Constraint::Length(64), Constraint::Min(30)]).areas(area)
    };
    let active_rows = app.renders.as_ref().map_or(0, |r| r.active().count()) as u16;
    let warn_row = app.renders.as_ref().is_some_and(vram_conflict) as u16;
    let active_h = (3 + active_rows.max(1) * 2 + warn_row).min(left.height.saturating_sub(6));
    let [top, bottom] =
        Layout::vertical([Constraint::Length(active_h), Constraint::Min(5)]).areas(left);
    draw_active(f, top, app);
    draw_history(f, bottom, app);
    if !narrow {
        let [now, chart] =
            Layout::vertical([Constraint::Length(8), Constraint::Min(6)]).areas(right);
        draw_gpu_now(f, now, app);
        draw_vram_chart(f, chart, app);
    }
}

fn phase_color(app: &App, phase: Phase) -> Color {
    let th = app.theme();
    match phase {
        Phase::Running => th.accent,
        Phase::Resident | Phase::Abandoned => th.warn,
        Phase::Done => th.ok,
        Phase::Failed => th.bad,
    }
}

fn draw_active(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, Some(1), "Ativos", app.renders_focus == 0);
    let active_focus = app.renders_focus == 0;
    let Some(snap) = &app.renders else {
        f.render_widget(
            Paragraph::new("lendo...").style(th.muted()).block(block),
            area,
        );
        return;
    };
    let now = winpath::epoch_now();
    let mut lines: Vec<Line> = Vec::new();
    if vram_conflict(snap) {
        lines.push(Line::styled(
            "Prévia de voz e job de GPU juntos: a VRAM não comporta",
            th.bold(th.bad),
        ));
    }
    for (i, v) in snap.active().enumerate() {
        let j = &v.job;
        let color = phase_color(app, v.phase);
        let elapsed = fmt_dur(now - j.started);
        let cursor = if active_focus && i == app.renders_active_sel {
            "▌"
        } else {
            " "
        };
        if v.phase == Phase::Resident {
            lines.push(Line::from(vec![
                Span::styled(cursor, th.bold(th.accent)),
                badge(kind_label(&j.kind), Color::Black, color),
                Span::styled(
                    format!(" voz residente  ~4 GB de VRAM  há {elapsed}"),
                    th.text(),
                ),
            ]));
            lines.push(Line::styled(
                "   libera com: scripts/previa-voz.sh stop",
                th.muted(),
            ));
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(cursor, th.bold(th.accent)),
            badge(kind_label(&j.kind), Color::Black, color),
            Span::styled(format!(" {}  ", title_of(v)), th.bold(color)),
            Span::styled(
                format!("{}/{} {}", j.step_n, j.step_total, j.step),
                th.text(),
            ),
            Span::styled(format!("  {elapsed}"), th.muted()),
        ]));
        // render tem progresso fino; as demais etapas só têm "etapa n de m"
        let (pct, extra) = match j.progress {
            Some(p) => {
                let eta = eta_secs(j, now)
                    .map(|s| format!("  faltam ~{}", fmt_dur(s)))
                    .unwrap_or_default();
                ((p * 100.0).round() as i32, eta)
            }
            None => (
                (j.step_n.saturating_sub(1) * 100)
                    .checked_div(j.step_total)
                    .unwrap_or(0) as i32,
                "  etapa sem percentual".to_string(),
            ),
        };
        lines.push(Line::from(vec![
            Span::raw("   "),
            Span::styled(text_bar(pct, 24), Style::default().fg(color)),
            Span::styled(format!(" {pct:>3}%"), th.text()),
            Span::styled(extra, th.muted()),
        ]));
    }
    if snap.active().next().is_none() {
        let msg = if snap.dir_exists {
            "nada rodando na GPU agora"
        } else {
            "nenhum job registrado ainda (rode scripts/render.sh no re-motion)"
        };
        lines.push(Line::styled(msg, th.muted()));
    }
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_history(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let focused = app.renders_focus == 1;
    let mut block = panel(&th, Some(2), "Histórico", focused);
    let history: Vec<&JobView> = app
        .renders
        .as_ref()
        .map(|r| r.history())
        .unwrap_or_default();
    if history.is_empty() {
        f.render_widget(
            Paragraph::new("sem jobs terminados")
                .style(th.muted())
                .block(block),
            area,
        );
        return;
    }
    let now = winpath::epoch_now();
    let sel = app.renders_sel.min(history.len() - 1);
    // o detalhe do job selecionado (ex.: "saiu com codigo 143") vai no rodapé do painel
    let detail = &history[sel].job.detail;
    if !detail.is_empty() {
        block = block.title_bottom(Line::styled(format!(" {detail} "), th.muted()));
    }
    let items: Vec<ListItem> = history
        .iter()
        .map(|v| {
            let (mark, label) = match v.phase {
                Phase::Done => ("✓", ""),
                Phase::Failed => ("✗", ""),
                _ => ("?", " abandonado"),
            };
            let ago = now - v.job.finished.unwrap_or(v.job.updated);
            ListItem::new(Line::from(vec![
                Span::styled(format!("{mark} "), th.bold(phase_color(app, v.phase))),
                Span::styled(format!("{:<7}", kind_label(&v.job.kind)), th.muted()),
                Span::styled(format!("{:<28}", title_of(v)), th.text()),
                Span::styled(format!("{:>7}", fmt_dur(duration(&v.job))), th.text()),
                Span::styled(format!("  há {}{label}", fmt_dur(ago)), th.muted()),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(block)
        .highlight_style(if focused {
            th.selected()
        } else {
            Style::default()
        })
        .highlight_symbol("▌");
    let mut st = ListState::default().with_selected(Some(sel));
    f.render_stateful_widget(list, area, &mut st);
}

fn draw_gpu_now(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, None, "GPU agora", false);
    let lines = match app.gpu.as_ref().and_then(|g| g.sample.as_ref()) {
        None => vec![Line::styled(
            "nvidia-smi não respondeu",
            Style::default().fg(th.bad),
        )],
        Some(s) => {
            let total = (s.vram_used_mb + s.vram_free_mb).max(1);
            let vram_pct = s.vram_used_mb * 100 / total;
            vec![
                Line::from(vec![
                    badge(&s.pstate, Color::Black, th.accent),
                    Span::styled(format!("  {:.0} W  {} °C", s.watts, s.temp_c), th.text()),
                ]),
                Line::from(vec![
                    Span::styled("Uso   ", th.muted()),
                    Span::styled(text_bar(s.util_pct, 20), Style::default().fg(th.accent)),
                    Span::styled(format!(" {}%", s.util_pct), th.text()),
                ]),
                Line::from(vec![
                    Span::styled("VRAM  ", th.muted()),
                    Span::styled(text_bar(vram_pct, 20), Style::default().fg(th.warn)),
                    Span::styled(
                        format!(
                            " {:.1}/{:.1} GB",
                            s.vram_used_mb as f64 / 1024.0,
                            total as f64 / 1024.0
                        ),
                        th.text(),
                    ),
                ]),
            ]
        }
    };
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_vram_chart(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, None, "VRAM - últimas 60 leituras (GB)", false);
    if app.vram_history.len() < 2 {
        f.render_widget(
            Paragraph::new("coletando...")
                .style(th.muted())
                .block(block),
            area,
        );
        return;
    }
    let gb = |mb: i32| mb as f64 / 1024.0;
    let data: Vec<(f64, f64)> = app
        .vram_history
        .iter()
        .enumerate()
        .map(|(i, v)| (i as f64, gb(*v)))
        .collect();
    let total = app
        .gpu
        .as_ref()
        .and_then(|g| g.sample.as_ref())
        .map_or(10.0, |s| gb(s.vram_used_mb + s.vram_free_mb))
        .ceil();
    let last = data.last().map_or(0.0, |p| p.1);
    let ds = Dataset::default()
        .marker(symbols::Marker::Braille)
        .graph_type(GraphType::Line)
        .style(Style::default().fg(th.warn))
        .data(&data);
    let chart =
        Chart::new(vec![ds])
            .block(block.title_top(
                Line::styled(format!(" {last:.1} GB "), th.bold(th.warn)).right_aligned(),
            ))
            .x_axis(Axis::default().bounds([0.0, 59.0]))
            .y_axis(
                Axis::default()
                    .bounds([0.0, total])
                    .labels([
                        "0".to_string(),
                        format!("{:.0}", total / 2.0),
                        format!("{total:.0}"),
                    ])
                    .style(th.muted()),
            );
    f.render_widget(chart, area);
}

fn phase_label(phase: Phase) -> &'static str {
    match phase {
        Phase::Running => "rodando",
        Phase::Resident => "residente (ocupa VRAM até parar)",
        Phase::Done => "concluído",
        Phase::Failed => "falhou",
        Phase::Abandoned => "abandonado (o processo sumiu sem avisar)",
    }
}

/// Etapas lidas dos marcadores `== etapa N: nome` que os scripts gravam no log.
fn steps_from_log(log: &[String]) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for l in log {
        let parsed = l
            .strip_prefix("== etapa ")
            .and_then(|r| r.split_once(": "))
            .and_then(|(n, name)| Some((n.trim().parse::<u32>().ok()?, name.trim().to_string())));
        if let Some((n, name)) = parsed {
            out.retain(|(m, _)| *m != n);
            out.push((n, name));
        }
    }
    out
}

fn draw_detail(f: &mut Frame, area: Rect, app: &App, id: &str) {
    let th = app.theme();
    let view = app
        .renders
        .as_ref()
        .and_then(|r| r.jobs.iter().find(|v| v.job.id == id));
    let Some(v) = view else {
        let block = panel(&th, None, "Job", true);
        f.render_widget(
            Paragraph::new(
                "este job não existe mais (o produtor poda os mais antigos). Esc volta.",
            )
            .style(th.muted())
            .block(block),
            area,
        );
        return;
    };
    let narrow = area.width < 90;
    let [left, right] = if narrow {
        let [a, b] = Layout::vertical([Constraint::Length(11), Constraint::Min(5)]).areas(area);
        [a, b]
    } else {
        Layout::horizontal([Constraint::Length(46), Constraint::Min(30)]).areas(area)
    };
    if narrow {
        draw_job_card(f, left, app, v);
    } else {
        let steps_h = (v.job.step_total.max(1) as u16 + 2).clamp(4, 12);
        let [card, steps, chart] = Layout::vertical([
            Constraint::Length(12),
            Constraint::Length(steps_h),
            Constraint::Min(6),
        ])
        .areas(left);
        draw_job_card(f, card, app, v);
        draw_steps(f, steps, app, v);
        draw_vram_chart(f, chart, app);
    }
    if narrow || app.renders_procs.is_empty() {
        draw_log(f, right, app, v);
    } else {
        let procs_h = (app.renders_procs.len() as u16 + 2).min(10);
        let [log, procs] =
            Layout::vertical([Constraint::Min(5), Constraint::Length(procs_h)]).areas(right);
        draw_log(f, log, app, v);
        draw_procs(f, procs, app);
    }
}

fn draw_procs(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let lines: Vec<Line> = app
        .renders_procs
        .iter()
        .map(|p| {
            let name = if p.count > 1 {
                format!("{} ×{}", p.name, p.count)
            } else {
                p.name.clone()
            };
            Line::from(vec![
                Span::styled(format!("{name:<30}"), th.text()),
                Span::styled(
                    format!("{:>6.0}% CPU", p.cpu_pct),
                    if p.cpu_pct >= 100.0 {
                        th.bold(th.accent)
                    } else {
                        th.text()
                    },
                ),
                Span::styled(
                    format!("   {:>5.1} GB", p.rss_mb as f64 / 1024.0),
                    th.muted(),
                ),
            ])
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines).block(panel(
            &th,
            None,
            "Processos do job (CPU: 100% = 1 núcleo)",
            false,
        )),
        area,
    );
}

/// Quadros por segundo do render, a partir do `N/M` que o `job.cjs watch` grava no detalhe.
fn frames_per_sec(j: &super::state::Job, now: i64) -> Option<(f64, u64, u64)> {
    let (n, m) = j.detail.split([',', ' ']).next()?.split_once('/')?;
    let (n, m): (u64, u64) = (n.parse().ok()?, m.parse().ok()?);
    let secs = (now - j.started).max(1) as f64;
    Some((n as f64 / secs, n, m))
}

fn draw_job_card(f: &mut Frame, area: Rect, app: &App, v: &JobView) {
    let th = app.theme();
    let j = &v.job;
    let color = phase_color(app, v.phase);
    let now = winpath::epoch_now();
    let mut lines = vec![
        Line::from(vec![
            badge(kind_label(&j.kind), Color::Black, color),
            Span::styled(format!(" {}", title_of(v)), th.bold(color)),
        ]),
        Line::from(vec![
            Span::styled("Estado  ", th.muted()),
            Span::styled(phase_label(v.phase), th.bold(color)),
        ]),
        Line::from(vec![
            Span::styled("Pid     ", th.muted()),
            Span::styled(
                format!("{}   GPU: {}", j.pid, if j.gpu { "sim" } else { "não" }),
                th.text(),
            ),
        ]),
    ];
    if v.phase.is_active() {
        lines.push(Line::from(vec![
            Span::styled("Rodando ", th.muted()),
            Span::styled(format!("há {}", fmt_dur(now - j.started)), th.text()),
        ]));
    } else {
        let ended = j.finished.unwrap_or(j.updated);
        lines.push(Line::from(vec![
            Span::styled("Durou   ", th.muted()),
            Span::styled(
                format!(
                    "{}  (terminou há {})",
                    fmt_dur(duration(j)),
                    fmt_dur(now - ended)
                ),
                th.text(),
            ),
        ]));
    }
    lines.push(Line::from(vec![
        Span::styled("Etapa   ", th.muted()),
        Span::styled(
            format!("{}/{} {}", j.step_n, j.step_total, j.step),
            th.text(),
        ),
    ]));
    let (pct, extra) = match j.progress {
        Some(p) => {
            let eta = if v.phase.is_active() {
                eta_secs(j, now)
                    .map(|s| format!("  faltam ~{}", fmt_dur(s)))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            ((p * 100.0).round() as i32, eta)
        }
        None => (
            (j.step_n
                .saturating_sub(if v.phase == Phase::Done { 0 } else { 1 })
                * 100)
                .checked_div(j.step_total)
                .unwrap_or(0) as i32,
            String::new(),
        ),
    };
    lines.push(Line::from(vec![
        Span::styled(text_bar(pct, 20), Style::default().fg(color)),
        Span::styled(format!(" {pct:>3}%"), th.text()),
        Span::styled(extra, th.muted()),
    ]));
    if let (true, Some((fps, n, m))) = (j.kind == "render", frames_per_sec(j, now)) {
        lines.push(Line::from(vec![
            Span::styled("Quadros ", th.muted()),
            Span::styled(format!("{n}/{m}  ~{fps:.1} por segundo (média)"), th.text()),
        ]));
    }
    if !j.detail.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("Detalhe ", th.muted()),
            Span::styled(j.detail.clone(), th.text()),
        ]));
    }
    lines.push(Line::styled(format!("id {}", j.id), th.muted()));
    f.render_widget(
        Paragraph::new(lines).block(panel(&th, None, "Job", true)),
        area,
    );
}

fn draw_steps(f: &mut Frame, area: Rect, app: &App, v: &JobView) {
    let th = app.theme();
    let j = &v.job;
    let known = steps_from_log(&app.renders_log);
    let mut lines: Vec<Line> = Vec::new();
    for n in 1..=j.step_total.max(j.step_n) {
        let name = if n == j.step_n && !j.step.is_empty() {
            j.step.clone()
        } else {
            known
                .iter()
                .find(|(m, _)| *m == n)
                .map(|(_, s)| s.clone())
                .unwrap_or_else(|| "(ainda não iniciada)".into())
        };
        let (mark, style) = if n < j.step_n || (n == j.step_n && v.phase == Phase::Done) {
            ("✓", th.bold(th.ok))
        } else if n == j.step_n {
            match v.phase {
                Phase::Running => ("▶", th.bold(th.accent)),
                Phase::Failed | Phase::Abandoned => ("✗", th.bold(th.bad)),
                _ => ("•", th.muted()),
            }
        } else {
            ("·", th.muted())
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark} {n}. "), style),
            Span::styled(name, if n == j.step_n { th.text() } else { th.muted() }),
        ]));
    }
    f.render_widget(
        Paragraph::new(lines).block(panel(&th, None, "Etapas", false)),
        area,
    );
}

fn draw_log(f: &mut Frame, area: Rect, app: &App, v: &JobView) {
    let th = app.theme();
    let live = if v.phase.is_active() {
        "ao vivo"
    } else {
        "encerrado"
    };
    let title = if app.renders_scroll > 0 {
        format!("Saída - rolando -{} (End volta ao fim)", app.renders_scroll)
    } else {
        format!("Saída - {live}")
    };
    let block = panel(&th, None, &title, true);
    let inner_h = area.height.saturating_sub(2) as usize;
    if app.renders_log.is_empty() {
        let msg =
            "sem saída registrada. Jobs iniciados antes desta versão dos scripts não têm log.";
        f.render_widget(Paragraph::new(msg).style(th.muted()).block(block), area);
        return;
    }
    let end = app.renders_log.len().saturating_sub(app.renders_scroll);
    let start = end.saturating_sub(inner_h);
    let lines: Vec<Line> = app.renders_log[start..end]
        .iter()
        .map(|l| {
            let style = if l.starts_with("== ") {
                th.bold(th.accent)
            } else {
                let low = l.to_lowercase();
                if low.contains("error") || low.contains("traceback") || low.contains("erro") {
                    Style::default().fg(th.bad)
                } else {
                    th.text()
                }
            };
            Line::styled(l.clone(), style)
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(block), area);
}
