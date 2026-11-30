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

/// Linhas editáveis, na ordem da tela. Zebar e Microfone só existem onde estão instalados.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Animacoes,
    Inicio,
    Mini,
    Zebar,
    Microfone,
}

impl Row {
    /// `(rótulo, explicação)`.
    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            Row::Animacoes => (
                "Animações",
                "transições entre telas e movimento da interface",
            ),
            Row::Inicio => (
                "Tela inicial",
                "onde o regolith abre (a linha de comando ainda vence)",
            ),
            Row::Mini => (
                "Painel mini",
                "painel lateral nas janelas do tmux; desligado, não volta com o tmux",
            ),
            Row::Zebar => (
                "Zebar",
                "sidebar do Windows; desligado, a barra de tarefas nativa volta",
            ),
            Row::Microfone => (
                "Microfone",
                "sempre ouvindo no Claude: record dita, finish envia (usa a placa)",
            ),
        }
    }
}

/// As linhas que aparecem agora.
pub fn rows(zebar: bool, mic: bool) -> Vec<Row> {
    let mut rows = vec![Row::Animacoes, Row::Inicio, Row::Mini];
    rows.extend(zebar.then_some(Row::Zebar));
    rows.extend(mic.then_some(Row::Microfone));
    rows
}

/// Texto do valor de uma linha.
pub fn value(cfg: &Settings, row: Row, zebar: Option<(bool, bool)>, mic: Option<bool>) -> String {
    match row {
        Row::Mini => if cfg.mini { "ligado" } else { "desligado" }.into(),
        Row::Zebar => match zebar {
            Some((true, true)) => "ligado".into(),
            Some((true, false)) => "ligado (fechado agora)".into(),
            _ => "desligado".into(),
        },
        Row::Microfone => if mic == Some(true) {
            "sempre ligado"
        } else {
            "só com /ouvir"
        }
        .into(),
        Row::Animacoes => if cfg.animacoes {
            "ligadas"
        } else {
            "desligadas"
        }
        .into(),
        Row::Inicio => SCREENS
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

    let shown = rows(app.settings_zebar.is_some(), app.settings_mic.is_some());
    let base = shown.len();
    let mut selected_line = 0;
    let mut lines = vec![Line::from("")];
    for (i, row) in shown.into_iter().enumerate() {
        let (label, note) = row.text();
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
        let off = match row {
            Row::Animacoes => !app.settings.animacoes,
            Row::Mini => !app.settings.mini,
            Row::Zebar => app.settings_zebar == Some((false, false)),
            Row::Microfone => app.settings_mic != Some(true),
            Row::Inicio => false,
        };
        let val = if off {
            Style::default().fg(th.muted)
        } else {
            Style::default().fg(th.ok)
        };
        lines.push(Line::from(vec![
            Span::styled(marker, Style::default().fg(th.accent)),
            Span::styled(format!("{label:<16}"), name),
            Span::styled(
                format!(
                    "{:<24}",
                    value(&app.settings, row, app.settings_zebar, app.settings_mic)
                ),
                val,
            ),
            Span::styled(note.to_string(), Style::default().fg(th.muted)),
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
