//! CALC tab state: the line being typed, the history of evaluated lines, the variables (`x = 3`, `ans`) and the
//! keypad cursor. Two modes share one line: `Insert` types text (every typed char lights its key on the keypad) and
//! `Keys` moves a cursor over the keypad (`calc_pad`) and presses keys with Enter.
//! The tab owns every key while it is on screen; leaving is asked through `Out::Leave` and done by `App`.
//! Nothing here touches the disk or the network: the history lives as long as the hub does.

use crate::calc_pad::{self, Act, COLS, PAD, ROWS};
use crate::calc_src::{self, Vars};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

/// Oldest lines are dropped past this many.
const MAX_HISTORY: usize = 200;
/// Longest line; more is never a real expression.
const MAX_INPUT: usize = 200;
/// How long a pressed key stays lit.
const FLASH: Duration = Duration::from_millis(180);

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub input: String,
    pub result: Result<f64, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Typing: letters are the expression, the keypad only lights up.
    #[default]
    Insert,
    /// The cursor is on the keypad; Enter presses the key under it.
    Keys,
}

/// What a key asks of the app besides changing the tab itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Out {
    Nothing,
    /// Put this text on the clipboard.
    Copy(String),
    /// Go back to Início.
    Leave,
}

pub struct CalcTab {
    pub history: Vec<Entry>,
    pub vars: Vars,
    /// The line being typed and the cursor in chars (not bytes).
    pub input: String,
    pub cursor: usize,
    pub status: Option<(String, bool)>,
    pub mode: Mode,
    /// The keypad cursor (row, column).
    pub sel: (usize, usize),
    /// The key that was just pressed and when it stops being lit.
    flash: Option<((usize, usize), Instant)>,
    /// Which history line Up/Down is showing (index into `history`), `None` while typing a fresh line.
    recall: Option<usize>,
    /// What was being typed before Up started recalling.
    draft: String,
}

impl Default for CalcTab {
    fn default() -> Self {
        CalcTab {
            history: Vec::new(),
            vars: Vars::new(),
            input: String::new(),
            cursor: 0,
            status: None,
            mode: Mode::default(),
            sel: calc_pad::START,
            flash: None,
            recall: None,
            draft: String::new(),
        }
    }
}

fn byte_at(s: &str, chars: usize) -> usize {
    s.char_indices().nth(chars).map_or(s.len(), |(i, _)| i)
}

impl CalcTab {
    fn len(&self) -> usize {
        self.input.chars().count()
    }

    pub fn last_ok(&self) -> Option<f64> {
        self.history
            .iter()
            .rev()
            .find_map(|l| l.result.as_ref().ok().copied())
    }

    /// The result of the line as typed so far, for the live preview; incomplete lines have none.
    pub fn preview(&self) -> Option<f64> {
        if self.input.trim().is_empty() {
            return None;
        }
        calc_src::eval(&self.input, &mut self.vars.clone()).ok()
    }

    /// Variables the user set (not `ans`), sorted by name.
    pub fn named_vars(&self) -> Vec<(&str, f64)> {
        let mut v: Vec<_> = self
            .vars
            .iter()
            .filter(|(k, _)| k.as_str() != "ans")
            .map(|(k, v)| (k.as_str(), *v))
            .collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        v
    }

    /// The keypad key lit right now, if any.
    pub fn lit(&self) -> Option<(usize, usize)> {
        self.flash.map(|(pos, _)| pos)
    }

    /// Lets a lit key go out; `now` is injected so tests do not sleep.
    pub fn tick(&mut self, now: Instant) {
        if self.flash.is_some_and(|(_, until)| now >= until) {
            self.flash = None;
        }
    }

    fn light(&mut self, pos: Option<(usize, usize)>) {
        if let Some(pos) = pos {
            self.flash = Some((pos, Instant::now() + FLASH));
        }
    }

    fn insert(&mut self, c: char) {
        if self.len() >= MAX_INPUT {
            return;
        }
        let at = byte_at(&self.input, self.cursor);
        self.input.insert(at, c);
        self.cursor += 1;
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            let at = byte_at(&self.input, self.cursor);
            self.input.remove(at);
        }
    }

    fn clear(&mut self) {
        self.input.clear();
        (self.cursor, self.recall) = (0, None);
    }

    fn submit(&mut self) {
        if self.input.trim().is_empty() {
            return;
        }
        let input = std::mem::take(&mut self.input);
        let result = calc_src::eval(&input, &mut self.vars);
        self.history.push(Entry {
            input: input.trim().to_string(),
            result,
        });
        if self.history.len() > MAX_HISTORY {
            self.history.remove(0);
        }
        (self.cursor, self.recall) = (0, None);
        self.draft.clear();
    }

    /// Presses the keypad key at `pos`: the same effect whether it came from Enter on the cursor or from typing.
    fn press(&mut self, pos: (usize, usize)) {
        self.light(Some(pos));
        match PAD[pos.0][pos.1].act {
            Act::Text(text) => text.chars().for_each(|c| self.insert(c)),
            Act::Clear => self.clear(),
            Act::Back => self.backspace(),
            Act::Equals => self.submit(),
        }
    }

    /// Up: older line into the input; the first Up keeps what was typed so Down can bring it back.
    fn older(&mut self) {
        let next = match self.recall {
            None if self.history.is_empty() => return,
            None => {
                self.draft = self.input.clone();
                self.history.len() - 1
            }
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.show(next);
    }

    fn newer(&mut self) {
        match self.recall {
            None => {}
            Some(i) if i + 1 < self.history.len() => self.show(i + 1),
            Some(_) => {
                self.recall = None;
                self.input = std::mem::take(&mut self.draft);
                self.cursor = self.len();
            }
        }
    }

    fn show(&mut self, i: usize) {
        self.recall = Some(i);
        self.input = self.history[i].input.clone();
        self.cursor = self.len();
    }

    fn step(&mut self, dr: isize, dc: isize) {
        let r = self.sel.0.saturating_add_signed(dr).min(ROWS - 1);
        let c = self.sel.1.saturating_add_signed(dc).min(COLS - 1);
        self.sel = (r, c);
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Out {
        self.status = None;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        // these work in both modes
        if ctrl {
            match key.code {
                KeyCode::Char('y') => match self.last_ok() {
                    Some(v) => return Out::Copy(calc_src::format_num(v)),
                    None => {
                        self.status = Some(("Ainda não tem resultado para copiar.".into(), false))
                    }
                },
                KeyCode::Char('u') => self.clear(),
                KeyCode::Char('l') => {
                    self.history.clear();
                    self.vars.clear();
                    self.recall = None;
                    self.status = Some(("Histórico e variáveis limpos.".into(), true));
                }
                KeyCode::Char('a') if self.mode == Mode::Insert => self.cursor = 0,
                KeyCode::Char('e') if self.mode == Mode::Insert => self.cursor = self.len(),
                _ => {}
            }
            return Out::Nothing;
        }
        match self.mode {
            Mode::Insert => self.insert_key(key.code, alt),
            Mode::Keys => return self.keys_key(key.code),
        }
        Out::Nothing
    }

    fn insert_key(&mut self, code: KeyCode, alt: bool) {
        match code {
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => self.mode = Mode::Keys,
            KeyCode::Char(c) if !alt => {
                self.insert(c);
                let before: String = self.input.chars().take(self.cursor).collect();
                // `(` that completes `sin(` lights `sin`, not the bare parenthesis
                self.light(calc_pad::for_suffix(&before).or_else(|| calc_pad::for_char(c)));
            }
            KeyCode::Enter => {
                self.light(calc_pad::find("="));
                self.submit();
            }
            KeyCode::Backspace => {
                self.light(calc_pad::find("⌫"));
                self.backspace();
            }
            KeyCode::Delete if self.cursor < self.len() => {
                let at = byte_at(&self.input, self.cursor);
                self.input.remove(at);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.len(),
            KeyCode::Up => self.older(),
            KeyCode::Down => self.newer(),
            _ => {}
        }
    }

    fn keys_key(&mut self, code: KeyCode) -> Out {
        match code {
            KeyCode::Esc | KeyCode::Char('q') => return Out::Leave,
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Char('i') | KeyCode::Insert => {
                self.mode = Mode::Insert
            }
            KeyCode::Char('h') | KeyCode::Left => self.step(0, -1),
            KeyCode::Char('l') | KeyCode::Right => self.step(0, 1),
            KeyCode::Char('k') | KeyCode::Up => self.step(-1, 0),
            KeyCode::Char('j') | KeyCode::Down => self.step(1, 0),
            KeyCode::Enter | KeyCode::Char(' ') => self.press(self.sel),
            _ => {}
        }
        Out::Nothing
    }

    pub fn copied(&mut self, note: (String, bool)) {
        self.status = Some(note);
    }
}

#[cfg(test)]
mod tests;
