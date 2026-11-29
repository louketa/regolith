//! A bash in a popup over Systems (`C`), started in the folder of the selected system.
//! Not a tab and not a tmux window: it lives only while the popup is open.

use ratatui::layout::Rect;
use ratatui::widgets::Block;
use std::path::{Path, PathBuf};
use term::Term;

pub struct Shell {
    pub term: Term,
    /// System id shown in the popup title.
    pub label: String,
    pub cwd: PathBuf,
    /// The keys go to bash. `Esc` drops the focus (the popup stays, bash keeps running): then `q`/`Esc` close it and `Enter`/`Insert` give the focus back.
    pub focused: bool,
}

/// The popup inside `area`: about 80% x 70%, centered, never bigger than the screen.
pub fn rect(area: Rect) -> Rect {
    let width = (area.width * 4 / 5).max(40).min(area.width);
    let height = (area.height * 7 / 10).max(10).min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// Where the shell paints: the popup minus its border.
pub fn body(area: Rect) -> Rect {
    Block::bordered().inner(rect(area))
}

/// Rcfile of the popup: sources `~/.bashrc`, then sets the git prompt.
const RCFILE: &str = include_str!("../assets/shell.bashrc");

/// Writes the rcfile under the cache dir; `None` (plain bash) when that fails: the prompt is not worth an error.
fn write_rcfile(home: &Path) -> Option<PathBuf> {
    let dir = paths::cache_dir(home);
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join("shell.bashrc");
    std::fs::write(&file, RCFILE).ok()?;
    Some(file)
}

impl Shell {
    /// `bash` in `cwd`, sized for a popup over `area` (the whole terminal).
    pub fn start(bash: &Path, label: &str, cwd: &Path, area: Rect) -> anyhow::Result<Shell> {
        let inner = body(area);
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let args: Vec<String> = write_rcfile(&home)
            .map(|f| vec!["--rcfile".into(), f.to_string_lossy().into_owned()])
            .unwrap_or_default();
        let term = Term::spawn(
            &bash.to_string_lossy(),
            &args,
            cwd,
            &[],
            inner.height,
            inner.width,
        )?;
        Ok(Shell {
            term,
            label: label.to_string(),
            cwd: cwd.to_path_buf(),
            focused: true,
        })
    }

    /// Follows the terminal size while the popup is open.
    pub fn resize(&mut self, area: Rect) {
        let inner = body(area);
        self.term.resize(inner.height, inner.width);
    }

    /// `exit` / Ctrl+D ended the shell: the popup goes away with it.
    pub fn finished(&self) -> bool {
        self.term.is_finished()
    }
}

#[cfg(test)]
mod tests;
