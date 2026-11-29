use crate::app::{App, MODES};
use crate::gpu::state::GPUMAX_STOCK;
use crate::ui::widgets::{badge, panel, panel_line, text_bar};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols,
    text::{Line, Span},
    widgets::{Axis, Chart, Dataset, GraphType, List, ListItem, ListState, Paragraph},
};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let narrow = area.width < 90;
    let [left, right] = if narrow {
        [area, Rect::default()]
    } else {
        Layout::horizontal([Constraint::Length(52), Constraint::Min(30)]).areas(area)
    };
    let [p1, p2, p3, p4] = Layout::vertical([
        Constraint::Length(7),
        Constraint::Length(6),
        Constraint::Length(7),
        Constraint::Min(5),
    ])
    .areas(left);
    draw_state(f, p1, app);
    draw_modes(f, p2, app);
    draw_protection(f, p3, app);
    draw_health(f, p4, app);
    if !narrow {
        let [top, bottom] =
            Layout::vertical([Constraint::Percentage(45), Constraint::Min(6)]).areas(right);
        draw_chart(f, top, app);
        draw_log(f, bottom, app);
    }
}

fn draw_state(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, Some(1), "Estado", app.gpu_focus == 0);
    let lines = match app.gpu.as_ref().and_then(|g| g.sample.as_ref()) {
        None => vec![Line::styled(
            "nvidia-smi não respondeu",
            Style::default().fg(th.bad),
        )],
        Some(s) => {
            let (accent, label) = if s.mem_mhz < 500 {
                // o "defeituoso" é da placa de quem liga o recurso pstates; nas outras, P8 é só o ocioso
                if app.sections.contains(&crate::app::Tab::Pstates) {
                    (th.bad, "P8 DEFEITUOSO")
                } else {
                    (th.warn, "MEMÓRIA EM OCIOSO")
                }
            } else if s.mem_mhz < 2000 {
                (th.warn, "MEMÓRIA EM ECONOMIA")
            } else {
                (th.ok, "MEMÓRIA EM BANDA CHEIA")
            };
            vec![
                Line::from(vec![
                    badge(&s.pstate, Color::Black, accent),
                    Span::raw("  "),
                    Span::styled(label, th.bold(accent)),
                ]),
                Line::from(vec![
                    Span::styled("Núcleo  ", th.muted()),
                    Span::styled(format!("{:>5} MHz", s.core_mhz), th.text()),
                    Span::styled("   Memória ", th.muted()),
                    Span::styled(format!("{:>5} MHz", s.mem_mhz), th.text()),
                ]),
                Line::from(vec![
                    Span::styled("Potência", th.muted()),
                    Span::styled(format!(" {:>4.0} W   ", s.watts), th.text()),
                    Span::styled("Temp ", th.muted()),
                    Span::styled(format!("{} °C", s.temp_c), th.text()),
                ]),
                Line::from(vec![
                    Span::styled("Uso     ", th.muted()),
                    Span::styled(text_bar(s.util_pct, 16), Style::default().fg(th.accent)),
                    Span::styled(format!(" {}%", s.util_pct), th.text()),
                ]),
                cap_line(app),
            ]
        }
    };
    f.render_widget(Paragraph::new(lines).block(block), area);
}

/// Teto do núcleo: undervolt por teto de clock (`u`, `-`/`+`).
fn cap_line(app: &App) -> Line<'static> {
    let th = app.theme();
    let cap = app
        .gpu
        .as_ref()
        .and_then(|g| g.daemon.as_ref())
        .and_then(|d| d.gpu_max);
    let mut spans = vec![Span::styled("Teto    ", th.muted())];
    match cap {
        None => spans.push(Span::styled(
            "daemon sem suporte (instale o patch)",
            th.muted(),
        )),
        Some(c) if c < GPUMAX_STOCK => {
            spans.push(Span::styled(format!("{c:>5} MHz "), th.text()));
            spans.push(badge("UNDERVOLT", Color::Black, th.ok));
        }
        Some(c) => {
            spans.push(Span::styled(format!("{c:>5} MHz "), th.text()));
            spans.push(Span::styled("fábrica  u = undervolt", th.muted()));
        }
    }
    Line::from(spans)
}

fn draw_modes(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let focused = app.gpu_focus == 1;
    let active = app
        .gpu
        .as_ref()
        .and_then(|g| g.daemon.as_ref())
        .map(|d| d.mem_target);
    let colors = [th.warn, th.ok];
    let items: Vec<ListItem> = MODES
        .iter()
        .enumerate()
        .map(|(i, (name, mem, watt, _))| {
            let mut head = vec![
                Span::styled(format!("{name:<11}"), th.bold(colors[i])),
                Span::styled(format!("mem {mem:<5} {watt}"), th.muted()),
            ];
            if active == Some(*mem) {
                head.push(Span::raw(" "));
                head.push(badge("ATIVO", Color::Black, colors[i]));
            }
            let desc = MODES[i].3.lines().next().unwrap_or("");
            ListItem::new(vec![
                Line::from(head),
                Line::styled(format!("  {desc}"), th.muted()),
            ])
        })
        .collect();
    let list = List::new(items)
        .block(panel(&th, Some(2), "Modos", focused))
        .highlight_style(if focused {
            th.selected()
        } else {
            Style::default()
        })
        .highlight_symbol("▌");
    let mut st = ListState::default().with_selected(Some(app.mode_sel));
    f.render_stateful_widget(list, area, &mut st);
}

fn draw_protection(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let focused = app.gpu_focus == 2;
    let d = app.gpu.as_ref().and_then(|g| g.daemon.as_ref());
    let on_off = |v: bool| {
        if v {
            ("ligado", th.ok)
        } else {
            ("desligado", th.muted)
        }
    };
    let (auto_t, auto_c) = on_off(d.map(|d| d.auto).unwrap_or(false));
    let (res_t, res_c) = on_off(d.map(|d| d.resume).unwrap_or(false));
    let (game_t, game_c) = on_off(crate::winpath::deepmode_enabled());
    let (prot_t, prot_c) = match d.and_then(|d| d.protected) {
        Some(true) => ("ATIVA", th.ok),
        Some(false) => ("DESLIGADA", th.bad),
        None => ("não encontrada", th.bad),
    };
    let items = vec![
        ListItem::new(Line::from(vec![
            Span::styled("AUTOMÁTICO     ", th.text()),
            Span::styled(auto_t, th.bold(auto_c)),
            Span::styled("  >40% sobe, 5 min desce", th.muted()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled("RETOMADA       ", th.text()),
            Span::styled(res_t, th.bold(res_c)),
            Span::styled("  reaplica ao acordar", th.muted()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled("MODO JOGO      ", th.text()),
            Span::styled(game_t, th.bold(game_c)),
            Span::styled("  fecha navegador, apps e WSL", th.muted()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled("DESLIGAR PROTEÇÃO", th.bold(th.bad)),
            Span::styled("  somente p/ testes", th.muted()),
        ])),
    ];
    let title = Line::from(vec![
        Span::raw(" "),
        Span::styled("[3]", Style::default().fg(th.accent2)),
        Span::styled(
            "─ Proteção ",
            if focused {
                th.bold(th.accent)
            } else {
                th.text()
            },
        ),
        Span::styled(
            format!("● {prot_t} "),
            Style::default().fg(prot_c).add_modifier(Modifier::BOLD),
        ),
    ]);
    let block = panel_line(&th, title, focused);
    let list = List::new(items)
        .block(block)
        .highlight_style(if focused {
            th.selected()
        } else {
            Style::default()
        })
        .highlight_symbol("▌");
    let mut st = ListState::default().with_selected(Some(app.prot_sel));
    f.render_stateful_widget(list, area, &mut st);
}

fn draw_health(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, Some(4), "Saúde (TDR)", app.gpu_focus == 3);
    let h = app
        .gpu
        .as_ref()
        .and_then(|g| g.daemon.as_ref())
        .and_then(|d| d.health.as_ref());
    let lines = match h {
        None => vec![Line::styled("sem dados do daemon", th.muted())],
        Some(h) => {
            let c = match h.seven_days {
                0 => th.ok,
                1..=2 => th.warn,
                _ => th.bad,
            };
            let seven = if h.seven_days == 0 {
                "nenhum TDR".to_string()
            } else {
                format!("{} TDR(s)", h.seven_days)
            };
            let last = h
                .last
                .as_deref()
                .map(format_last)
                .unwrap_or_else(|| "sem registro".into());
            vec![
                Line::from(vec![
                    Span::styled("Sem TDR há  ", th.muted()),
                    Span::styled(h.since_text.clone(), th.bold(c)),
                ]),
                Line::from(vec![
                    Span::styled("Últimos 7 d ", th.muted()),
                    Span::styled(seven, th.bold(c)),
                ]),
                Line::from(vec![
                    Span::styled("Último      ", th.muted()),
                    Span::styled(last, th.text()),
                ]),
            ]
        }
    };
    f.render_widget(Paragraph::new(lines).block(block), area);
}

/// "2026-10-09T01:24:25" -> "09/10 01:24"
fn format_last(iso: &str) -> String {
    match (iso.get(5..7), iso.get(8..10), iso.get(11..16)) {
        (Some(m), Some(d), Some(hm)) => format!("{d}/{m} {hm}"),
        _ => iso.to_string(),
    }
}

fn draw_chart(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, None, "Potência - últimas 60 leituras", false);
    let data: Vec<(f64, f64)> = app
        .watt_history
        .iter()
        .enumerate()
        .map(|(i, w)| (i as f64, *w))
        .collect();
    if data.len() < 2 {
        f.render_widget(
            Paragraph::new("coletando...")
                .style(th.muted())
                .block(block),
            area,
        );
        return;
    }
    let max = data.iter().map(|p| p.1).fold(100.0_f64, f64::max).ceil();
    let last = data.last().map(|p| p.1).unwrap_or(0.0);
    let color = if last < 45.0 { th.warn } else { th.ok };
    let ds = Dataset::default()
        .marker(symbols::Marker::Braille)
        .graph_type(GraphType::Line)
        .style(Style::default().fg(color))
        .data(&data);
    let chart = Chart::new(vec![ds])
        .block(
            block.title_top(Line::styled(format!(" {last:.0} W "), th.bold(color)).right_aligned()),
        )
        .x_axis(Axis::default().bounds([0.0, 59.0]))
        .y_axis(
            Axis::default()
                .bounds([0.0, max])
                .labels([
                    "0".to_string(),
                    format!("{:.0}", max / 2.0),
                    format!("{max:.0}"),
                ])
                .style(th.muted()),
        );
    f.render_widget(chart, area);
}

fn draw_log(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, None, "nvlock.log", false);
    let h = area.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = app
        .gpu
        .as_ref()
        .map(|g| g.log_tail.as_slice())
        .unwrap_or(&[])
        .iter()
        .rev()
        .take(h)
        .rev()
        .map(|l| {
            let c = if l.contains("FALHOU")
                || l.contains("ok=False")
                || l.contains("PROTECAO DESLIGADA")
            {
                th.bad
            } else if l.contains("ALERTA") {
                th.warn
            } else {
                th.muted
            };
            Line::styled(l.clone(), Style::default().fg(c))
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(block), area);
}
