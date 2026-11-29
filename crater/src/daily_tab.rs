//! DAILY tab state: what I did since the last workday (collected from git, Azure DevOps and optionally
//! GitHub) and the daily text the model writes from it. Same shape as `home_tab`: keys return a `Cmd`,
//! `exec` runs it off the UI thread, `apply` folds the `Msg` back. Collecting is cheap and runs on entering the
//! tab; the model only runs when asked (`g`), and today's saved daily is loaded back instead of paying again.

use crate::daily_src::{self, Context};
use crate::home_src::now_unix;
use bot_worker::http::CurlFetch;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::PathBuf;
use std::sync::Arc;

const PAGE: usize = 10;

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Collect,
    Generate(Context),
    Copy(String),
}

pub struct Generated {
    pub text: String,
    /// The text is good even when the file could not be written.
    pub save_error: Option<String>,
}

pub enum Msg {
    /// `saved` is today's daily already on disk, if any.
    Collected {
        ctx: Context,
        saved: Option<String>,
    },
    Generated(Result<Generated, String>),
    Copied(Result<&'static str, String>),
}

/// What `exec` needs from the app: home (config, saved dailies), the folders of the systems and the HTTP seam.
pub struct Env {
    pub home: PathBuf,
    pub dirs: Vec<PathBuf>,
    pub fetch: Arc<CurlFetch>,
}

#[derive(Default)]
pub struct DailyTab {
    pub ctx: Option<Context>,
    pub text: Option<String>,
    pub status: Option<(String, bool)>,
    /// Lines the daily is scrolled down from the top.
    pub scroll: usize,
    started: bool,
    collecting: bool,
    generating: bool,
}

impl DailyTab {
    pub fn collecting(&self) -> bool {
        self.collecting
    }

    pub fn generating(&self) -> bool {
        self.generating
    }

    /// Collects once, when the tab is first on screen (`r` collects again).
    pub fn tick(&mut self) -> Vec<Cmd> {
        if self.started {
            return Vec::new();
        }
        self.started = true;
        self.collecting = true;
        vec![Cmd::Collect]
    }

    fn max_scroll(&self) -> usize {
        self.text
            .as_ref()
            .map_or(0, |t| t.lines().count().saturating_sub(1))
    }

    fn say(&mut self, text: &str) {
        self.status = Some((text.to_string(), false));
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Option<Cmd> {
        self.status = None;
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.scroll = (self.scroll + 1).min(self.max_scroll())
            }
            KeyCode::Char('k') | KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::PageDown => self.scroll = (self.scroll + PAGE).min(self.max_scroll()),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(PAGE),
            KeyCode::Home => self.scroll = 0,
            KeyCode::Char('r') if self.collecting => self.say("Já estou coletando."),
            KeyCode::Char('r') => {
                self.collecting = true;
                return Some(Cmd::Collect);
            }
            KeyCode::Char('g') | KeyCode::Enter => {
                if self.generating {
                    self.say("Já estou gerando a daily.");
                } else if let Some(ctx) = self.ctx.as_ref() {
                    if ctx.is_empty() {
                        self.say("Sem commits nem work items no período: nada para resumir.");
                    } else {
                        self.generating = true;
                        return Some(Cmd::Generate(ctx.clone()));
                    }
                } else {
                    self.say("Ainda coletando os dados.");
                }
            }
            KeyCode::Char('y') => match &self.text {
                Some(text) => return Some(Cmd::Copy(text.clone())),
                None => self.say("Ainda não tem daily para copiar (g gera)."),
            },
            _ => {}
        }
        None
    }

    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Collected { ctx, saved } => {
                self.collecting = false;
                // a daily written by the model in this run is newer than the one on disk
                if self.text.is_none() {
                    self.text = saved;
                }
                self.ctx = Some(ctx);
            }
            Msg::Generated(Ok(done)) => {
                self.generating = false;
                self.text = Some(done.text);
                self.scroll = 0;
                self.status = Some(match done.save_error {
                    Some(e) => (format!("Daily gerada, mas {e}."), false),
                    None => ("Daily gerada e salva.".to_string(), true),
                });
            }
            Msg::Generated(Err(e)) => {
                self.generating = false;
                self.status = Some((e, false));
            }
            Msg::Copied(result) => {
                self.status = Some(result.map_or_else(
                    |e| (e, false),
                    |tool| (format!("Daily copiada ({tool})."), true),
                ))
            }
        }
    }
}

pub fn exec(env: &Env, cmd: Cmd) -> Msg {
    match cmd {
        Cmd::Collect => {
            let (cfg, config_error) = match daily_src::load_config(&env.home) {
                Ok(cfg) => (cfg, None),
                Err(e) => (daily_src::Config::default(), Some(e)),
            };
            let mut ctx = daily_src::collect(&cfg, &env.dirs, now_unix(), &*env.fetch);
            ctx.warnings.extend(config_error);
            let saved = daily_src::load(&daily_src::daily_dir(&env.home), &ctx.today);
            Msg::Collected { ctx, saved }
        }
        Cmd::Generate(ctx) => {
            let cfg = daily_src::load_config(&env.home).unwrap_or_default();
            let result = daily_src::run_claude(
                &daily_src::build_prompt(&ctx),
                cfg.model.as_deref(),
                &env.home,
                daily_src::CLAUDE_TIMEOUT,
            )
            .map(|text| {
                let save_error =
                    daily_src::save(&daily_src::daily_dir(&env.home), &ctx.today, &text).err();
                Generated { text, save_error }
            });
            Msg::Generated(result)
        }
        Cmd::Copy(text) => Msg::Copied(daily_src::copy(&text)),
    }
}

#[cfg(test)]
mod tests;
