//! A tela CONFIG (`,`): as configurações que o TUI e a GUI compartilham (`regolith-core::settings`). A GUI mostra as mesmas
//! linhas na tela Configurações, mais as da janela (iniciar com o Windows, bandeja...), que só existem lá.

use crate::app::App;
use crate::ui::{key_hints, panel, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use regolith_core::settings::{SCREENS, Settings, TABS};

/// Linhas editáveis, na ordem da tela: `(rótulo, explicação)`. A última (Zebar) só existe no WSL com o Zebar instalado.
pub const ROWS: [(&str, &str); 4] = [
    (
        "Animações",
        "transições entre telas e movimento da interface",
    ),
    (
        "Tela inicial",
        "onde o regolith abre (a linha de comando ainda vence)",
    ),
    (
        "Painel mini",
        "painel lateral nas janelas do tmux; desligado, não volta com o tmux",
    ),
    (
        "Zebar",
        "sidebar do Windows; desligado, a barra de tarefas nativa volta",
    ),
];

/// Quantas linhas aparecem agora.
pub fn row_count(zebar: bool) -> usize {
    if zebar { ROWS.len() } else { ROWS.len() - 1 }
}

/// Texto do valor de uma linha.
pub fn value(cfg: &Settings, row: usize, zebar: Option<(bool, bool)>) -> String {
    match row {
        2 => if cfg.mini { "ligado" } else { "desligado" }.into(),
        3 => match zebar {
            Some((true, true)) => "ligado".into(),
            Some((true, false)) => "ligado (fechado agora)".into(),
            _ => "desligado".into(),
        },
        0 => if cfg.animacoes {
            "ligadas"
        } else {
            "desligadas"
        }
        .into(),
        _ => SCREENS
            .iter()
            .find(|(k, _)| *k == cfg.inicio)
            .map_or(cfg.inicio.clone(), |(_, l)| (*l).into()),
    }
}

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    let base = row_count(app.settings_zebar.is_some());
    let mut selected_line = 0;
    let mut lines = vec![Line::from("")];
    for (i, (label, note)) in ROWS
        .iter()
        .enumerate()
        .take(row_count(app.settings_zebar.is_some()))
    {
        let on = i == app.settings_sel;
        if on {
            selected_line = lines.len();
        }
        let marker = if on { "▌ " } else { "  " };
        let name = Style::default().add_modifier(if on {
            Modifier::BOLD
        } else {
            Modifier::empty()
        });
        let off = (i == 0 && !app.settings.animacoes)
            || (i == 2 && !app.settings.mini)
            || (i == 3 && app.settings_zebar == Some((false, false)));
        let val = if off {
            Style::default().fg(th.muted)
        } else {
            Style::default().fg(th.ok)
        };
        lines.push(Line::from(vec![
            Span::styled(marker, Style::default().fg(th.accent)),
            Span::styled(format!("{label:<16}"), name),
            Span::styled(
                format!("{:<24}", value(&app.settings, i, app.settings_zebar)),
                val,
            ),
            Span::styled((*note).to_string(), Style::default().fg(th.muted)),
        ]));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "  SISTEMAS NAS LISTAS (ocultar não apaga nem para nada)",
        Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
    )));
    for (i, (target, label)) in app.hide_targets().iter().enumerate() {
        let on = base + i == app.settings_sel;
        if on {
            selected_line = lines.len();
        }
        let project = target.split_once('/').map(|(p, _)| p);
        let by_project = project.is_some_and(|p| app.settings.ocultos.iter().any(|o| o == p));
        let own = app.settings.ocultos.contains(target);
        let value = match (by_project, own) {
            (true, _) => "oculto (projeto)",
            (false, true) => "oculto",
            (false, false) => "visível",
        };
        let color = if by_project || own { th.muted } else { th.ok };
        let (indent, style) = if project.is_some() {
            ("    ", Style::default())
        } else {
            ("", Style::default().add_modifier(Modifier::BOLD))
        };
        lines.push(Line::from(vec![
            Span::styled(if on { "▌ " } else { "  " }, Style::default().fg(th.accent)),
            Span::styled(format!("{:<44}", format!("{indent}{label}")), style),
            Span::styled(value, Style::default().fg(color)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  ABAS (espaço mostra/oculta, J/K reordena)",
        Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
    )));
    let tabs_at = base + app.hide_targets().len();
    for (i, key) in app.settings.tab_order().into_iter().enumerate() {
        let on = tabs_at + i == app.settings_sel;
        if on {
            selected_line = lines.len();
        }
        let label = TABS.iter().find(|t| t.0 == key).map_or(key, |t| t.1);
        let hidden = app.settings.tab_hidden(key);
        lines.push(Line::from(vec![
            Span::styled(if on { "▌ " } else { "  " }, Style::default().fg(th.accent)),
            Span::raw(format!("{label:<44}")),
            Span::styled(
                if hidden { "oculta" } else { "visível" },
                Style::default().fg(if hidden { th.muted } else { th.ok }),
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Só na GUI: iniciar com o Windows, bandeja (segundo plano), sempre no topo, pausar quando oculta.",
        Style::default().fg(th.muted),
    )));
    // keeps the selected line on screen (the panel border takes two rows)
    let height = usize::from(body.height.saturating_sub(2));
    let offset = (selected_line + 2).saturating_sub(height) as u16;
    f.render_widget(
        Paragraph::new(lines)
            .scroll((offset, 0))
            .block(panel("CONFIGURAÇÕES", th)),
        body,
    );

    let (text, color) = match &app.settings_status {
        Some((msg, ok)) => (format!(" {msg}"), if *ok { th.ok } else { th.bad }),
        None => (
            app.settings_file
                .as_ref()
                .map_or(String::new(), |p| format!(" {}", p.display())),
            th.muted,
        ),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    f.render_widget(
        Paragraph::new(key_hints(
            &[
                ("j/k", "mover"),
                ("⏎ espaço h l", "alterar"),
                ("Esc q , O", "fechar"),
            ],
            th,
        )),
        help,
    );
}
