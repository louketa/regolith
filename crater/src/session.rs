//! An embedded lazygit/lazydocker/btop/wtf running in a tab.

use crate::app::Tab;
use crate::inspect::Launch;
use std::time::{Duration, Instant};
use term::Term;

/// lazygit/lazydocker only read their theme on start; wait for the engine to finish writing it.
const THEME_SETTLE: Duration = Duration::from_millis(1500);

/// An app that paints within this never gets the "opening…" card.
const SPLASH_AFTER: Duration = Duration::from_millis(120);
/// Once the card is up it stays at least this long, so it never flickers.
const SPLASH_MIN: Duration = Duration::from_millis(400);
/// Past this a silent program is left alone (the card would only mislead).
const SPLASH_MAX: Duration = Duration::from_secs(10);

/// When the "opening…" card is on screen: only for apps slow to paint, for a while at least, and never forever.
pub struct Splash {
    started: Instant,
    shown_at: Option<Instant>,
    painted: bool,
}

impl Splash {
    pub fn new(now: Instant) -> Self {
        Splash {
            started: now,
            shown_at: None,
            painted: false,
        }
    }

    /// Still worth looking at the screen (and updating) at `now`.
    pub fn watching(&self, now: Instant) -> bool {
        !self.painted && now.duration_since(self.started) < SPLASH_MAX
    }

    pub fn update(&mut self, now: Instant, painted: bool, alive: bool) {
        self.painted |= painted;
        let age = now.duration_since(self.started);
        if !self.painted
            && alive
            && self.shown_at.is_none()
            && (SPLASH_AFTER..SPLASH_MAX).contains(&age)
        {
            self.shown_at = Some(now);
        }
    }

    pub fn visible(&self, now: Instant) -> bool {
        self.shown_at.is_some_and(|at| {
            (!self.painted && now.duration_since(self.started) < SPLASH_MAX)
                || now.duration_since(at) < SPLASH_MIN
        })
    }
}

pub struct Session {
    pub launch: Launch,
    pub term: Option<Term>,
    pub error: Option<String>,
    /// The Ctrl+\ prefix was pressed and the next key is a hub command.
    pub prefix: bool,
    /// The tab the tool was opened from, so closing it goes back there (`None` = no known origin).
    pub from: Option<Tab>,
    restart_at: Option<Instant>,
    splash: Splash,
}

impl Session {
    pub fn start(launch: Launch, rows: u16, cols: u16) -> Self {
        let mut s = Session {
            launch,
            term: None,
            error: None,
            prefix: false,
            from: None,
            restart_at: None,
            splash: Splash::new(Instant::now()),
        };
        s.spawn(rows, cols);
        s
    }

    fn spawn(&mut self, rows: u16, cols: u16) {
        self.term = None; // dropping the old one kills it
        self.splash = Splash::new(Instant::now());
        let l = &self.launch;
        match Term::spawn(
            &l.program.to_string_lossy(),
            &l.args,
            &l.cwd,
            &l.env,
            rows,
            cols,
        ) {
            Ok(t) => {
                self.term = Some(t);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    pub fn restart(&mut self, rows: u16, cols: u16) {
        self.restart_at = None;
        self.spawn(rows, cols);
    }

    pub fn exited_ok(&mut self) -> bool {
        self.term.as_mut().is_some_and(|t| t.exited_ok())
    }

    pub fn alive(&self) -> bool {
        self.term.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// The theme changed: restart shortly so the program rereads its colors (wtf watches its own config
    /// and recolors live, so restarting it would only throw away what it already loaded).
    pub fn theme_changed(&mut self) {
        if self.alive() && self.launch.tool != crate::inspect::Tool::Wtf {
            self.restart_at = Some(Instant::now() + THEME_SETTLE);
        }
    }

    /// The "opening…" card should be drawn instead of the (still silent) program.
    pub fn splash_visible(&self) -> bool {
        self.alive() && self.splash.visible(Instant::now())
    }

    pub fn tick(&mut self, rows: u16, cols: u16) {
        let now = Instant::now();
        if self.splash.watching(now) {
            let painted = self.term.as_ref().is_some_and(|t| t.painted());
            self.splash.update(now, painted, self.alive());
        }
        if self.restart_at.is_some_and(|at| Instant::now() >= at) {
            self.restart(rows, cols);
        }
        if let Some(t) = &mut self.term {
            t.resize(rows, cols);
        }
    }
}

#[cfg(test)]
mod tests;
