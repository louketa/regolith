//! Aba AVISOS: agentes do Claude ao vivo, histórico dos toasts e a config deles (`regolith_core::toasts`).

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use regolith_core::toasts::{self, Config, FIELDS, Live, Sent};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Releitura dos arquivos enquanto a aba está na tela.
const REFRESH: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    History,
    Config,
}

pub struct ToastsTab {
    pub home: PathBuf,
    pub cfg: Config,
    pub live: Vec<Live>,
    pub history: Vec<Sent>,
    pub pane: Pane,
    pub hist_sel: usize,
    pub cfg_sel: usize,
    /// Resultado da última ação (ou erro de leitura), na linha de status.
    pub notice: Option<String>,
    loaded: Option<Instant>,
}

impl ToastsTab {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            cfg: Config::default(),
            live: Vec::new(),
            history: Vec::new(),
            pane: Pane::History,
            hist_sel: 0,
            cfg_sel: 0,
            notice: None,
            loaded: None,
        }
    }

    pub fn reload(&mut self) {
        let (cfg, err) = Config::load(&self.home);
        self.cfg = cfg;
        if err.is_some() {
            self.notice = err;
        }
        self.live = toasts::live(&toasts::runtime_dir());
        self.history = toasts::history(&toasts::history_path(&self.home));
        self.hist_sel = self.hist_sel.min(self.history.len().saturating_sub(1));
        self.loaded = Some(Instant::now());
    }

    /// Chamado a cada volta do laço enquanto a aba está aberta.
    pub fn tick(&mut self) {
        if self.loaded.is_none_or(|t| t.elapsed() >= REFRESH) {
            self.reload();
        }
    }

    fn save(&mut self) {
        self.notice = match self.cfg.save(&self.home) {
            Ok(()) => Some(format!("salvo em {}", Config::path(&self.home).display())),
            Err(e) => Some(format!("erro: {e:#}")),
        };
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => {
                self.pane = match self.pane {
                    Pane::History => Pane::Config,
                    Pane::Config => Pane::History,
                }
            }
            KeyCode::Char('j') | KeyCode::Down => self.move_sel(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_sel(-1),
            KeyCode::Char('r') => {
                self.notice = None;
                self.reload();
            }
            _ if self.pane == Pane::History => self.history_key(key),
            _ => self.config_key(key),
        }
    }

    fn move_sel(&mut self, d: isize) {
        let (sel, len) = match self.pane {
            Pane::History => (&mut self.hist_sel, self.history.len()),
            Pane::Config => (&mut self.cfg_sel, FIELDS.len()),
        };
        *sel = (*sel as isize + d).clamp(0, len.saturating_sub(1) as isize) as usize;
    }

    fn history_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter | KeyCode::Char('o') => {
                if let Some(s) = self.history.get(self.hist_sel) {
                    self.notice = Some(match toasts::reshow(&self.home, s) {
                        Ok(()) => format!("toast reaberto: {}", s.title),
                        Err(e) => format!("erro: {e:#}"),
                    });
                }
            }
            KeyCode::Char('X') => {
                self.notice = Some(
                    match toasts::clear_history(&toasts::history_path(&self.home)) {
                        Ok(()) => "histórico apagado".into(),
                        Err(e) => format!("erro: {e:#}"),
                    },
                );
                self.reload();
            }
            _ => {}
        }
    }

    fn config_key(&mut self, key: KeyEvent) {
        let field = FIELDS[self.cfg_sel].key;
        let dir = match key.code {
            KeyCode::Enter
            | KeyCode::Char(' ')
            | KeyCode::Char('l')
            | KeyCode::Right
            | KeyCode::Char('+') => 1,
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('-') => -1,
            _ => return,
        };
        self.cfg.step(field, dir);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyModifiers;

    fn k(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    #[test]
    fn tab_switches_pane_and_selection_is_clamped() {
        let mut t = ToastsTab::new(PathBuf::from("/nonexistent"));
        t.on_key(k(KeyCode::Char('j')));
        assert_eq!(t.hist_sel, 0, "empty history keeps the cursor at 0");
        t.on_key(k(KeyCode::Tab));
        assert_eq!(t.pane, Pane::Config);
        for _ in 0..20 {
            t.on_key(k(KeyCode::Char('j')));
        }
        assert_eq!(t.cfg_sel, FIELDS.len() - 1);
    }

    #[test]
    fn config_keys_change_and_save() {
        let home = std::env::temp_dir().join(format!("toasts-tab-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let mut t = ToastsTab::new(home.clone());
        t.pane = Pane::Config;
        t.on_key(k(KeyCode::Char(' ')));
        assert!(!t.cfg.ativo);
        let (saved, _) = Config::load(&home);
        std::fs::remove_dir_all(&home).ok();
        assert!(!saved.ativo, "the change is written to toasts.toml");
    }
}
