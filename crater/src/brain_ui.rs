//! Aba MEGA BRAIN: o microfone no meio. Estado, teclas e desenho; ouvir, casar a frase e executar é do
//! `regolith_core::brain` (o mesmo da GUI).

use crate::app::App;
use crate::ui::{fit, key_hints, panel, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use regolith_core::brain::{Brain, Snapshot, Status};
use serde_json::json;
use std::path::PathBuf;

const MIC: [&str; 6] = [
    "▄████▄",
    "██████",
    "██████",
    "▀▄ ▀▀▀▀ ▄▀",
    "▀▀██▀▀",
    "▄▄▄██▄▄▄",
];
const SILENCES: [u32; 4] = [30, 60, 300, 900];

#[derive(Default)]
pub struct BrainTab {
    brain: Option<Brain>,
    /// Opções à mostra (depois de abrir o microfone).
    pub open: bool,
    pub selected: usize,
    /// `L` recolhe o painel de baixo (o que aconteceu / nota).
    hide_log: bool,
}

impl BrainTab {
    pub fn enter(&mut self, home: PathBuf) {
        self.brain.get_or_insert_with(|| Brain::new(home)).reload();
    }

    /// Sair da aba desliga o microfone: nada fica ouvindo escondido.
    pub fn leave(&mut self) {
        if let Some(b) = &mut self.brain {
            b.stop();
        }
        self.open = false;
    }

    pub fn tick(&mut self) {
        if let Some(b) = &mut self.brain {
            b.tick();
        }
    }

    pub fn waiting_yes(&self) -> bool {
        self.brain
            .as_ref()
            .is_some_and(|b| b.snapshot().pending.is_some())
    }

    fn toggle(&mut self) {
        self.open = !self.open;
        if let Some(b) = &mut self.brain {
            if self.open { b.listen() } else { b.stop() }
        }
    }

    /// `true` = o usuário pediu para editar os atalhos (aba CRIAR).
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        let Some(snap) = self.brain.as_ref().map(Brain::snapshot) else {
            return false;
        };
        let n = snap.shortcuts.len();
        match key.code {
            KeyCode::Char(' ') => self.toggle(),
            KeyCode::Enter if !self.open => self.toggle(),
            KeyCode::Esc if self.open => self.toggle(),
            KeyCode::Char('j') | KeyCode::Down if n > 0 => self.selected = (self.selected + 1) % n,
            KeyCode::Char('k') | KeyCode::Up if n > 0 => {
                self.selected = (self.selected + n - 1) % n
            }
            KeyCode::Char('e') => return true,
            KeyCode::Char('L') => self.hide_log = !self.hide_log,
            code => {
                let Some(b) = &mut self.brain else {
                    return false;
                };
                let pending = snap.pending.is_some();
                match code {
                    KeyCode::Enter => {
                        if let Some(s) = snap.shortcuts.get(self.selected) {
                            b.run(&s.id, "");
                        }
                    }
                    KeyCode::Char(c @ '1'..='9') => {
                        if let Some(s) = snap.shortcuts.get(c as usize - '1' as usize) {
                            b.run(&s.id, "");
                        }
                    }
                    KeyCode::Char('s' | 'y') if pending => b.confirm(true),
                    KeyCode::Char('n') if pending => b.confirm(false),
                    KeyCode::Char('f') => b.finish_note(),
                    KeyCode::Char('t') if snap.busy => {
                        self.open = true;
                        b.take_mic();
                    }
                    KeyCode::Char('c') => {
                        let on = !b.confirm_all;
                        b.set_option("megabrain_confirmar", &json!(on));
                    }
                    KeyCode::Char('d') => {
                        let next = SILENCES
                            .iter()
                            .copied()
                            .find(|s| *s > b.silence)
                            .unwrap_or(SILENCES[0]);
                        b.set_option("megabrain_silencio", &json!(next));
                    }
                    KeyCode::Char('r') => b.reload(),
                    _ => {}
                }
            }
        }
        false
    }
}

fn status_text(s: &Snapshot) -> String {
    if let Some(note) = &s.note {
        return format!("anotando · {} linha(s)", note.lines.len());
    }
    match s.status {
        Status::Off => "microfone desligado",
        Status::Loading => "carregando o modelo…",
        Status::Listening => "pode falar",
        Status::Hearing => "ouvindo…",
    }
    .into()
}

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let tab = &app.brain_tab;
    let [strip_area, body, log_area, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(if tab.hide_log { 0 } else { 7 }),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);
    let Some(brain) = &tab.brain else { return };
    let s = brain.snapshot();

    let color = match s.status {
        Status::Off => th.muted,
        Status::Loading => th.warn,
        Status::Listening | Status::Hearing => th.accent,
    };
    let mut lines: Vec<Line> = MIC
        .iter()
        .map(|l| Line::from(Span::styled(*l, Style::default().fg(color))))
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(status_text(&s), th.bold(color))));
    let hint = s.unavailable.clone().unwrap_or_else(|| {
        if s.note.is_some() {
            format!("diga \"{}\" (ou f) para salvar a nota", s.finish_word)
        } else if tab.open {
            "diga o nome de uma opção ou escolha na lista".into()
        } else {
            "espaço liga o microfone".into()
        }
    });
    lines.push(Line::from(Span::styled(hint, th.muted())));
    if !s.heard.is_empty() {
        lines.push(Line::from(format!("\"{}\"", s.heard)));
    }
    if s.busy {
        lines.push(Line::from(Span::styled(
            "o microfone está com uma sessão do Claude: t pega para cá",
            Style::default().fg(th.warn),
        )));
    }
    if let Some(p) = &s.pending {
        let what = if p.texto.is_empty() {
            p.nome.clone()
        } else {
            format!("{}: {}", p.nome, p.texto)
        };
        lines.push(Line::from(Span::styled(
            format!("{what}?  s confirma · n cancela"),
            th.bold(th.accent2),
        )));
    }
    if let Some(e) = &s.error {
        lines.push(Line::from(Span::styled(
            e.clone(),
            Style::default().fg(th.bad),
        )));
    }
    let show = tab.open || s.note.is_some();
    let block = panel("MEGA BRAIN", th);
    let inner = block.inner(body);
    f.render_widget(block, body);
    let top = (lines.len() as u16).min(inner.height);
    // fechado, o microfone fica no meio; aberto, sobe e a lista aparece embaixo
    let pad = if show {
        0
    } else {
        inner.height.saturating_sub(top) / 2
    };
    let [_, mic_area, list_area] = Layout::vertical([
        Constraint::Length(pad),
        Constraint::Length(top),
        Constraint::Min(0),
    ])
    .areas(inner);
    f.render_widget(
        Paragraph::new(lines).centered().wrap(Wrap { trim: true }),
        mic_area,
    );
    if show {
        let items: Vec<ListItem> = s
            .shortcuts
            .iter()
            .enumerate()
            .map(|(i, sc)| {
                let key = if i < 9 {
                    (i + 1).to_string()
                } else {
                    " ".into()
                };
                let say = sc
                    .falar
                    .first()
                    .map_or(String::new(), |p| format!("\"{p}\""));
                ListItem::new(Line::from(vec![
                    Span::styled(format!(" {key}  "), th.bold(th.accent2)),
                    Span::raw(format!("{} ", fit(&sc.nome, 28))),
                    Span::styled(say, th.muted()),
                ]))
            })
            .collect();
        let mut state = ListState::default().with_selected(Some(tab.selected));
        let [_, mid, _] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Max(70),
            Constraint::Fill(1),
        ])
        .areas(list_area);
        f.render_stateful_widget(
            List::new(items).highlight_style(th.selected()),
            mid,
            &mut state,
        );
    }

    let mut log: Vec<Line> = s
        .log
        .iter()
        .take(5)
        .map(|e| {
            let color = if e.ok { th.ok } else { th.muted };
            Line::from(Span::styled(
                format!(" {}", e.text),
                Style::default().fg(color),
            ))
        })
        .collect();
    let title = if let Some(note) = &s.note {
        log = note
            .lines
            .iter()
            .rev()
            .take(5)
            .rev()
            .map(|l| Line::from(format!(" {l}")))
            .collect();
        "NOTA"
    } else {
        "O QUE ACONTECEU"
    };
    f.render_widget(Paragraph::new(log).block(panel(title, th)), log_area);

    f.render_widget(
        Paragraph::new(format!(
            " desliga após {}s de silêncio · confirmar antes de agir: {}",
            brain.silence,
            if brain.confirm_all {
                "sempre"
            } else {
                "só comandos"
            }
        ))
        .style(th.muted()),
        status,
    );
    f.render_widget(
        Paragraph::new(key_hints(
            &[
                ("espaço", "microfone"),
                ("⏎ 1-9", "opção"),
                ("f", "salvar nota"),
                ("d", "silêncio"),
                ("c", "confirmar"),
                ("L", "recolher"),
                ("e", "atalhos"),
                ("?", "ajuda"),
            ],
            th,
        )),
        help,
    );
}
