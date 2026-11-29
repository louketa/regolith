//! State of the SSH tab: the connections listed in `~/.config/regolith/ssh.toml` (override with `HUB_SSH_CONFIG`).
//! The file stays out of the repo on purpose: it names real servers. Enter on one opens `ssh` with its
//! arguments in an embedded session (see `App::ssh_key` and `inspect::ssh`).

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// One connection: the arguments handed to `ssh` as they would be typed after the command.
#[derive(Clone, Debug, PartialEq)]
pub struct SshEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub args: Vec<String>,
}

#[derive(Default)]
pub struct SshTab {
    pub entries: Vec<SshEntry>,
    pub selected: usize,
    /// Why the file could not be read (a missing file is not an error: the tab just says how to create it).
    pub error: Option<String>,
    path: Option<PathBuf>,
    home: PathBuf,
}

#[derive(Deserialize)]
struct Raw {
    name: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    args: Vec<String>,
}

/// `~/` at the start of an argument (a key file) is the home folder: no shell expands it for us.
fn expand_home(arg: &str, home: &Path) -> String {
    match arg.strip_prefix("~/") {
        Some(rest) => home.join(rest).display().to_string(),
        None => arg.to_string(),
    }
}

/// Entries in file order. An entry needs at least one argument; errors name the entry, never print its arguments.
pub fn parse(text: &str, home: &Path) -> Result<Vec<SshEntry>, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|_| "ssh.toml não é um TOML válido".to_string())?;
    table
        .into_iter()
        .map(|(id, value)| {
            let raw: Raw = value.try_into().map_err(|_| {
                format!("[{id}] em ssh.toml tem campos inválidos (args deve ser uma lista)")
            })?;
            if raw.args.is_empty() {
                return Err(format!("[{id}] em ssh.toml precisa de args = [\"...\"]"));
            }
            Ok(SshEntry {
                name: raw.name.unwrap_or_else(|| id.clone()),
                description: raw.description,
                args: raw.args.iter().map(|a| expand_home(a, home)).collect(),
                id,
            })
        })
        .collect()
}

/// Where the connections live: `HUB_SSH_CONFIG`, else `~/.config/regolith/ssh.toml`.
pub fn config_path(home: &Path) -> PathBuf {
    std::env::var_os("HUB_SSH_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::config_dir(home).join("ssh.toml"))
}

impl SshTab {
    pub fn load(path: &Path, home: &Path) -> SshTab {
        let mut tab = SshTab {
            path: Some(path.to_path_buf()),
            home: home.to_path_buf(),
            ..SshTab::default()
        };
        tab.reload();
        tab
    }

    /// Rereads the file; a missing one is an empty list, a broken one an error with an empty list.
    pub fn reload(&mut self) {
        let Some(path) = &self.path else { return };
        let (entries, error) = match std::fs::read_to_string(path) {
            Ok(text) => match parse(&text, &self.home) {
                Ok(entries) => (entries, None),
                Err(e) => (Vec::new(), Some(e)),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(_) => (Vec::new(), Some("não consegui ler o ssh.toml".to_string())),
        };
        self.selected = self.selected.min(entries.len().saturating_sub(1));
        (self.entries, self.error) = (entries, error);
    }

    /// `Some(index)` when Enter asks to open that connection.
    pub fn on_key(&mut self, key: KeyEvent) -> Option<usize> {
        let n = self.entries.len();
        match key.code {
            KeyCode::Char('j') | KeyCode::Down if n > 0 => self.selected = (self.selected + 1) % n,
            KeyCode::Char('k') | KeyCode::Up if n > 0 => {
                self.selected = (self.selected + n - 1) % n
            }
            KeyCode::Char('r') => self.reload(),
            KeyCode::Enter if n > 0 => return Some(self.selected),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests;
