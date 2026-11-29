use super::activity::{self, Event};
use super::live::STUCK_AFTER_MS;
use super::server::{PROFILES, Phase, Watched};
use crate::app::App;
use crate::ui::widgets::{badge, panel, text_bar};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use std::time::{SystemTime, UNIX_EPOCH};

const SPINNER: [char; 4] = ['⠋', '⠙', '⠹', '⠸'];

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let narrow = area.width < 90;
    let [left, right] = if narrow {
        [area, Rect::default()]
    } else {
        Layout::horizontal([Constraint::Length(52), Constraint::Min(30)]).areas(area)
    };
    let [p1, p2, p3] = Layout::vertical([
        Constraint::Length(9),
        Constraint::Length(10),
        Constraint::Min(5),
    ])
    .areas(left);
    draw_server(f, p1, app);
    draw_profiles(f, p2, app);
    draw_agent(f, p3, app);
    if !narrow {
        let [top, bottom] =
            Layout::vertical([Constraint::Length(20), Constraint::Min(6)]).areas(right);
        draw_details(f, top, app);
        draw_log(f, bottom, app);
    }
}

fn draw_server(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let block = panel(&th, Some(1), "Servidor", app.qwen_focus == 0);
    let Some(q) = &app.qwen else {
        f.render_widget(
            Paragraph::new("consultando...")
                .style(th.muted())
                .block(block),
            area,
        );
        return;
    };
    let (accent, badge_t, label) = match q.server.phase {
        Phase::Up => (
            th.ok,
            "NO AR",
            match q.server.active_profile {
                Some(p) => format!("perfil {p}"),
                None => "perfil não reconhecido".into(),
            },
        ),
        Phase::Loading => (th.warn, "SUBINDO", "carregando o modelo na VRAM".into()),
        Phase::Down => (th.bad, "PARADO", "servidor fora do ar".into()),
    };
    let mut lines = vec![Line::from(vec![
        badge(badge_t, Color::Black, accent),
        Span::raw("  "),
        Span::styled(label, th.bold(accent)),
    ])];
    if let Some(g) = &q.gpu {
        let folga_c = if g.vram_free_mb > 0 && g.vram_free_mb < 400 {
            th.warn
        } else {
            th.text
        };
        lines.push(Line::from(vec![
            Span::styled("VRAM em uso ", th.muted()),
            Span::styled(format!("{:>5} MB", g.vram_used_mb), th.text()),
            Span::styled("  Folga ", th.muted()),
            Span::styled(
                format!("{:>5} MB", g.vram_free_mb),
                Style::default().fg(folga_c),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("Uso GPU     ", th.muted()),
            Span::styled(text_bar(g.util_pct, 14), Style::default().fg(th.accent)),
            Span::styled(format!(" {}%", g.util_pct), th.text()),
        ]));
    }
    lines.push(Line::from(vec![
        Span::styled("RAM         ", th.muted()),
        Span::styled(format!("{:>5.1} GB", q.server.ram_gb), th.text()),
        Span::styled("  Contexto ", th.muted()),
        Span::styled(format!("{}k", q.server.ctx / 1024), th.text()),
    ]));
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_profiles(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let focused = app.qwen_focus == 1;
    let colors = [th.accent, th.accent2, th.warn, th.bad];
    let active = app.qwen.as_ref().and_then(|q| q.server.active_profile);
    let saved = app.qwen.as_ref().map(|q| q.saved_profile.as_str());
    let items: Vec<ListItem> = PROFILES
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut head = vec![
                Span::styled(format!("{:<12}", p.name), th.bold(colors[i])),
                Span::styled(p.desc, th.muted()),
            ];
            if active == Some(p.id) {
                head.push(Span::raw(" "));
                head.push(badge("ATIVO", Color::Black, colors[i]));
            } else if saved == Some(p.id) {
                head.push(Span::styled(" (último)", th.muted()));
            }
            ListItem::new(vec![Line::from(head)])
        })
        .collect();
    let list = List::new(items)
        .block(panel(&th, Some(2), "Perfis", focused))
        .highlight_style(if focused {
            th.selected()
        } else {
            Style::default()
        })
        .highlight_symbol("▌");
    let mut st = ListState::default().with_selected(Some(app.profile_sel));
    f.render_stateful_widget(list, area, &mut st);
}

/// Painel 100% display: acompanha sozinho o projeto com atividade mais recente
/// (`App::watched`, via `agent::pick_watched`) — nunca focado, nada pra selecionar.
fn draw_agent(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let Some(w) = app.watched.as_ref() else {
        let body = vec![
            Line::styled("nenhum projeto com atividade ainda", th.muted()),
            Line::styled(
                "rode /local-agent num projeto pra aparecer aqui",
                th.muted(),
            ),
        ];
        f.render_widget(
            Paragraph::new(body).wrap(Wrap { trim: false }).block(panel(
                &th,
                None,
                "Agente opencode",
                false,
            )),
            area,
        );
        return;
    };
    let active = w.active_agent.as_deref();
    let colors = [th.accent, th.accent2, th.warn, th.bad];
    let items: Vec<ListItem> = w
        .scope
        .agents
        .iter()
        .enumerate()
        .map(|(i, (id, label))| {
            let mut spans = vec![Span::styled(
                label.clone(),
                th.bold(colors[i % colors.len()]),
            )];
            if active == Some(id.as_str()) {
                spans.push(Span::raw(" "));
                spans.push(badge("ATIVO", Color::Black, colors[i % colors.len()]));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let title = format!("Agente opencode · {}", w.scope.label);
    f.render_widget(
        List::new(items).block(panel(&th, None, &title, false)),
        area,
    );
}

fn draw_details(f: &mut Frame, area: Rect, app: &App) {
    match app.watched.as_ref() {
        Some(w) if !w.activity.is_empty() => draw_activity(f, area, app, w),
        _ => draw_profile_details(f, area, app),
    }
}

fn draw_profile_details(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let p = PROFILES[app.profile_sel];
    let lines = vec![
        Line::from(vec![
            Span::styled(p.name, th.bold(th.accent)),
            Span::styled(format!("  {}", p.desc), th.muted()),
        ]),
        Line::styled(p.note, th.text()),
        Line::raw(""),
        Line::styled(
            "// calibrado por medição em 16-09-2026 nesta placa",
            th.muted(),
        ),
        Line::styled(
            "// trocar de perfil reinicia o servidor - a sessão do opencode é perdida",
            th.muted(),
        ),
        Line::styled(
            "// o agente vale para o próximo 'opencode' aberto",
            th.muted(),
        ),
        Line::raw(""),
        Line::from(vec![
            Span::styled("endpoint :: ", th.muted()),
            Span::styled("http://127.0.0.1:8080/v1", th.bold(th.accent)),
        ]),
    ];
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(&th, None, "Detalhes", false)),
        area,
    );
}

/// "Claude → agente" ao vivo (spinner enquanto uma chamada está em andamento) + até 5 chamadas
/// recentes concluídas, lidas de `.claude/local-agent.log` via `Watched`.
fn draw_activity(f: &mut Frame, area: Rect, app: &App, w: &Watched) {
    let th = app.theme();
    let entries = activity::parse_lines(&w.activity);
    let mut lines = Vec::new();
    match activity::current_call(&entries, w.log_mtime) {
        Some(agent) => {
            let frame = SPINNER[(millis_since_epoch() / 150) as usize % SPINNER.len()];
            let elapsed = SystemTime::now()
                .duration_since(w.log_mtime)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            lines.push(Line::from(vec![
                Span::styled("Claude → ", th.bold(th.accent)),
                Span::styled(agent.to_string(), th.bold(th.accent2)),
                Span::raw("  "),
                Span::styled(format!("{frame} chamando... ({elapsed}s)"), th.text()),
            ]));
        }
        None => lines.push(Line::styled("Claude — ocioso", th.muted())),
    }
    let now_ms = millis_since_epoch() as i64;
    let fresh = activity::current_call(&entries, w.log_mtime).is_some();
    // O `START` é a última escrita do log: `log_mtime` marca o começo da chamada. Uma sessão mais antiga
    // que isso é de outra chamada (a nova ainda não gravou nada) e não pode ser exibida como a atual.
    let call_start_ms = w
        .log_mtime
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let live = w.live.as_ref().filter(|l| {
        if fresh {
            l.started_ms >= call_start_ms - 2_000
        } else {
            l.quiet_for_ms(now_ms) < 120_000
        }
    });
    let mut history = 5;
    if fresh && live.is_none() {
        history = 3;
        lines.push(Line::from(vec![
            Span::styled("sessão ", th.muted()),
            Span::styled("aguardando o agente iniciar...", th.muted()),
        ]));
    }
    if let Some(l) = live {
        history = 3;
        let quiet_s = l.quiet_for_ms(now_ms) / 1000;
        let state = if !fresh {
            Span::styled("concluído", th.muted())
        } else if l.quiet_for_ms(now_ms) > STUCK_AFTER_MS {
            Span::styled(
                format!("sem atividade há {quiet_s}s (travou?)"),
                th.bold(th.bad),
            )
        } else {
            Span::styled(
                format!("etapa {} · {}s", l.steps.max(1), l.elapsed_s(now_ms)),
                th.text(),
            )
        };
        lines.push(Line::from(vec![Span::styled("sessão ", th.muted()), state]));
        for t in l.tools.iter().rev().take(5).rev() {
            let (mark, color) = match t.status.as_str() {
                "completed" => ("✓", th.ok),
                "error" => ("✗", th.bad),
                _ => ("…", th.warn),
            };
            let target: String = t
                .target
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(90)
                .collect();
            lines.push(Line::from(vec![
                Span::styled(format!("{mark} "), Style::default().fg(color)),
                Span::styled(format!("{} ", t.tool), th.bold(th.accent2)),
                Span::styled(target, th.text()),
            ]));
        }
        for row in l.last_text.lines().filter(|r| !r.trim().is_empty()).take(4) {
            lines.push(Line::styled(
                format!("│ {}", row.chars().take(120).collect::<String>()),
                th.muted(),
            ));
        }
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("histórico:", th.muted()));
    for e in entries
        .iter()
        .rev()
        .filter(|e| e.event != Event::Start)
        .take(history)
    {
        let (mark, color) = if e.event == Event::Ok {
            ("✓", th.ok)
        } else {
            ("✗", th.bad)
        };
        let hhmm = e.ts.get(11..16).unwrap_or(&e.ts);
        lines.push(Line::from(vec![
            Span::styled(format!("{hhmm} "), th.muted()),
            Span::styled(format!("{mark} "), Style::default().fg(color)),
            Span::styled(e.agent.clone(), th.text()),
            Span::styled(format!("  {}", e.note), th.muted()),
        ]));
    }
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(
                &th,
                None,
                &format!("Claude → agente · {}", w.scope.label),
                false,
            )),
        area,
    );
}

fn millis_since_epoch() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn draw_log(f: &mut Frame, area: Rect, app: &App) {
    let th = app.theme();
    let h = area.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = app
        .qwen
        .as_ref()
        .map(|q| q.log_tail.as_slice())
        .unwrap_or(&[])
        .iter()
        .rev()
        .take(h)
        .rev()
        .map(|l| {
            Line::styled(
                l.clone(),
                Style::default().fg(if l.contains("EXC") || l.contains("ERRO") {
                    th.bad
                } else {
                    th.muted
                }),
            )
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines).block(panel(&th, None, "qwen.log", false)),
        area,
    );
}
