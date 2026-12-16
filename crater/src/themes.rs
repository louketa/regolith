//! The TEMAS tab: pick a theme with a live preview. The engine runs on a worker thread so the UI never
//! blocks; previews are debounced, and leaving the tab (or quitting) restores the theme that was active.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use theme_engine::Ctx;
use theme_engine::ctx::CLASSIC;
use theme_engine::install::{activate, preview_live, preview_wezterm};
use theme_engine::palette::{self, label, load, palettes};
use theme_engine::state::{current, last_theme};
use toml::Table;

/// Holding j/k only previews the theme the cursor settles on.
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(120);

enum Job {
    /// Debounced preview while browsing.
    Preview(String),
    /// Preview that must happen now (restoring the original theme).
    PreviewNow(String),
    /// Make the theme the active one (full `theme set`).
    Apply(String),
    Stop,
}

pub enum Msg {
    Applied(String),
    Error(String),
}

pub struct Themes {
    ctx: Option<Ctx>,
    /// The themes `j`/`k` walk through. The original look (`classic`) is kept apart, see `has_original`.
    pub names: Vec<String>,
    pub selected: usize,
    /// `classic` exists, and is shown below the list as its own entry (reached with `o`).
    pub has_original: bool,
    /// The cursor is on the original entry instead of `names[selected]`.
    pub on_original: bool,
    /// The theme that is really active (what Esc/leaving goes back to).
    pub original: String,
    /// The theme currently on screen (original, or a preview of another one).
    pub shown: String,
    /// Palette of the highlighted theme, for the swatches.
    pub detail: Option<Table>,
    pub status: Option<(String, bool)>,
    jobs: Sender<Job>,
    msgs: Receiver<Msg>,
    worker: Option<JoinHandle<()>>,
}

fn run_worker(ctx: Ctx, jobs: Receiver<Job>, msgs: Sender<Msg>) {
    let mut carried: Option<Job> = None;
    loop {
        let job = match carried.take() {
            Some(j) => j,
            None => match jobs.recv() {
                Ok(j) => j,
                Err(_) => return,
            },
        };
        match job {
            Job::Stop => return,
            Job::Preview(mut name) => {
                // coalesce: the newest preview wins; any other job ends the wait and runs next
                loop {
                    match jobs.recv_timeout(PREVIEW_DEBOUNCE) {
                        Ok(Job::Preview(next)) => name = next,
                        Ok(other) => {
                            carried = Some(other);
                            break;
                        }
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                if !matches!(
                    carried,
                    Some(Job::Apply(_) | Job::Stop | Job::PreviewNow(_))
                ) {
                    // sem regravar o arquivo do WezTerm: isso o faz recarregar a config inteira (1 a 3 s) a cada item
                    if let Err(e) = preview_live(&ctx, &name) {
                        let _ = msgs.send(Msg::Error(format!("prévia de {name}: {e:#}")));
                    }
                }
            }
            Job::PreviewNow(name) => {
                if let Err(e) = preview_wezterm(&ctx, &name) {
                    let _ = msgs.send(Msg::Error(format!("restaurando {name}: {e:#}")));
                }
            }
            Job::Apply(name) => match activate(&ctx, &name) {
                Ok(_) => {
                    let _ = msgs.send(Msg::Applied(name));
                }
                Err(e) => {
                    let _ = msgs.send(Msg::Error(format!("aplicando {name}: {e:#}")));
                }
            },
        }
    }
}

impl Themes {
    pub fn new() -> Themes {
        let ctx = Ctx::from_env().ok();
        let (jobs, job_rx) = mpsc::channel();
        let (msg_tx, msgs) = mpsc::channel();
        let worker = ctx
            .clone()
            .map(|c| thread::spawn(move || run_worker(c, job_rx, msg_tx)));
        let mut t = Themes {
            ctx,
            names: Vec::new(),
            selected: 0,
            has_original: false,
            on_original: false,
            original: String::new(),
            shown: String::new(),
            detail: None,
            status: None,
            jobs,
            msgs,
            worker,
        };
        t.refresh();
        t
    }

    /// Re-reads palettes and the active theme (called when the tab is entered).
    pub fn refresh(&mut self) {
        let Some(ctx) = &self.ctx else { return };
        let all = palettes(ctx);
        self.has_original = all.iter().any(|n| n == CLASSIC);
        self.names = all.into_iter().filter(|n| n != CLASSIC).collect();
        self.original = current(ctx);
        self.shown = self.original.clone();
        self.sync_cursor_to_original();
        self.load_detail();
    }

    /// Puts the cursor on the active theme; when the original look is active, on the original entry.
    fn sync_cursor_to_original(&mut self) {
        self.on_original = self.has_original && self.original == CLASSIC;
        let anchor = if self.on_original {
            self.ctx.as_ref().map(last_theme).unwrap_or_default()
        } else {
            self.original.clone()
        };
        self.selected = self.names.iter().position(|n| *n == anchor).unwrap_or(0);
    }

    fn load_detail(&mut self) {
        self.detail = match (&self.ctx, self.highlighted()) {
            (Some(ctx), Some(name)) => load(ctx, name).ok(),
            _ => None,
        };
    }

    pub fn highlighted(&self) -> Option<&str> {
        if self.on_original {
            Some(CLASSIC)
        } else {
            self.names.get(self.selected).map(String::as_str)
        }
    }

    pub fn label_of(&self, name: &str) -> String {
        self.ctx
            .as_ref()
            .and_then(|c| load(c, name).ok())
            .map(|p| label(&p))
            .unwrap_or_else(|| name.to_string())
    }

    /// True while a theme other than the active one is showing.
    pub fn previewing(&self) -> bool {
        self.shown != self.original
    }

    pub fn poll(&mut self) {
        while let Ok(msg) = self.msgs.try_recv() {
            match msg {
                Msg::Applied(name) => {
                    self.original = name.clone();
                    self.shown = name.clone();
                    self.status = Some((format!("Tema aplicado: {name}"), true));
                }
                Msg::Error(e) => self.status = Some((e, false)),
            }
        }
    }

    /// Previews whatever the cursor is on now (if it is not already on screen).
    fn preview_highlighted(&mut self) {
        let Some(name) = self.highlighted().map(String::from) else {
            return;
        };
        self.load_detail();
        if name != self.shown {
            self.shown = name.clone();
            self.status = Some((format!("Prévia: {name} (⏎ aplica · Esc volta)"), true));
            let _ = self.jobs.send(Job::Preview(name));
        }
    }

    fn move_by(&mut self, delta: isize) {
        if self.on_original {
            // leaving the original entry: back into the list, at the theme that was used last
            self.on_original = false;
            self.selected = self
                .ctx
                .as_ref()
                .map(last_theme)
                .and_then(|t| self.names.iter().position(|n| *n == t))
                .unwrap_or(0);
        } else if !self.names.is_empty() {
            let last = self.names.len() as isize - 1;
            self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
        }
        self.preview_highlighted();
    }

    fn go_original(&mut self) {
        if self.has_original && !self.on_original {
            self.on_original = true;
            self.preview_highlighted();
        }
    }

    /// Brings the active theme back on screen if a preview is showing.
    pub fn restore(&mut self) {
        if self.previewing() {
            self.shown = self.original.clone();
            let _ = self.jobs.send(Job::PreviewNow(self.original.clone()));
        }
    }

    /// Handles a key; returns true when the key was consumed.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::Char('g') | KeyCode::Home => self.move_by(-(self.selected as isize)),
            KeyCode::Char('G') | KeyCode::End => self.move_by(self.names.len() as isize),
            KeyCode::Char('o') => self.go_original(),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(name) = self.highlighted().map(String::from) {
                    self.status = Some((format!("Aplicando {name}…"), true));
                    self.shown = name.clone();
                    let _ = self.jobs.send(Job::Apply(name));
                }
            }
            KeyCode::Esc => {
                self.restore();
                self.sync_cursor_to_original();
                self.load_detail();
                self.status = Some((format!("Voltou para {}", self.original), true));
            }
            _ => return false,
        }
        true
    }

    /// Stops the worker and, if a preview is on screen, puts the active theme back before exiting.
    pub fn shutdown(&mut self) {
        let restore = self.previewing().then(|| self.original.clone());
        if let Some(name) = restore {
            let _ = self.jobs.send(Job::PreviewNow(name));
        }
        let _ = self.jobs.send(Job::Stop);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Hex colors of a palette section as `(key, hex)` pairs, in file order.
pub fn section_colors(p: &Table, section: &str) -> Vec<(String, String)> {
    p.get(section)
        .and_then(toml::Value::as_table)
        .map(|t| {
            t.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn list_colors(p: &Table, key: &str) -> Vec<String> {
    p.get("colors")
        .and_then(toml::Value::as_table)
        .and_then(|c| c.get(key))
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

pub fn feature_text(p: &Table) -> Vec<String> {
    ["tmux", "glass", "opacity", "claude", "zsh_theme"]
        .iter()
        .filter_map(|k| {
            palette::feature(p, k).map(|v| match v {
                toml::Value::Boolean(b) => format!("{k}: {b}"),
                other => format!("{k}: {}", theme_engine::template::py_str(other)),
            })
        })
        .collect()
}
