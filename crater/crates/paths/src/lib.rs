//! Runtime folders shared by `hub` and `hub-bot-worker`: config, cache and data.
//!
//! The folders are named `regolith`. Before that they were named `oxid-moon` and, before that,
//! `hub-tui`, so every lookup falls back to the newest old folder that exists, and `migrate`
//! renames it on first run and leaves a symlink per old name behind (an older `hub` on another
//! machine keeps working).

use std::path::{Path, PathBuf};

/// Current folder name under `~/.config`, `~/.cache` and `~/.local/share`.
pub const NAME: &str = "regolith";
/// Previous folder names, newest first: still read when they are the only ones that exist.
pub const LEGACY: [&str; 2] = ["oxid-moon", "hub-tui"];

const BASES: [&str; 3] = [".config", ".cache", ".local/share"];

/// `~/.config/regolith` (or the newest legacy folder while only that one exists).
pub fn config_dir(home: &Path) -> PathBuf {
    resolve(&home.join(".config"))
}

/// Folder with the user's configuration files (`*.toml`, `projects/`, `tabs/`): the link
/// `~/.config/regolith/configuracoes` (made by `restore.sh`, pointing at the repo's or the private
/// `configuracoes/`); without it, `config_dir` itself.
pub fn confs_dir(home: &Path) -> PathBuf {
    let base = config_dir(home);
    let confs = base.join("configuracoes");
    if confs.is_dir() { confs } else { base }
}

/// Files that belong to one machine (hidden systems and tabs, mini panel, resources): with the machine
/// layer present they live there and are never shared.
pub const MACHINE_FILES: [&str; 1] = ["settings.toml"];

/// The machine's own layer of the config repo: the link `~/.config/regolith/maquina`, pointing at
/// `regolith-config/maquinas/<host>` (made by `scripts/config-repo.sh`).
pub fn machine_dir(home: &Path) -> PathBuf {
    config_dir(home).join("maquina")
}

/// One configuration file or folder. With the machine layer, a file found there (or one of
/// `MACHINE_FILES`) comes from it. Otherwise from `confs_dir`; a file still only in `config_dir` is
/// used where it is; a missing one is created in `confs_dir`.
pub fn conf_file(home: &Path, name: &str) -> PathBuf {
    let machine = machine_dir(home);
    if machine.is_dir() {
        let own = machine.join(name);
        if exists(&own) || MACHINE_FILES.contains(&name) {
            return own;
        }
    }
    let new = confs_dir(home).join(name);
    let old = config_dir(home).join(name);
    if !exists(&new) && exists(&old) {
        old
    } else {
        new
    }
}

/// `~/.cache/regolith` (or the legacy folder, see `config_dir`).
pub fn cache_dir(home: &Path) -> PathBuf {
    resolve(&home.join(".cache"))
}

/// `~/.local/share/regolith` (or the legacy folder, see `config_dir`).
pub fn data_dir(home: &Path) -> PathBuf {
    resolve(&home.join(".local/share"))
}

/// `regolith` wins when it exists; else the newest legacy folder that exists; else `regolith`
/// (a fresh machine).
fn resolve(base: &Path) -> PathBuf {
    let new = base.join(NAME);
    if exists(&new) {
        return new;
    }
    LEGACY
        .iter()
        .map(|l| base.join(l))
        .find(|p| exists(p))
        .unwrap_or(new)
}

/// A dangling symlink still counts: it is something the user (or `migrate`) put there.
fn exists(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// Renames the legacy folders to `regolith` and leaves a symlink for every old name behind.
/// Only a real legacy folder is moved (the newest one), and only when `regolith` is absent. It
/// never reads the files (tokens keep their mode) and never fails: on any error the legacy
/// fallback of `resolve` keeps working.
pub fn migrate(home: &Path) {
    for base in BASES {
        migrate_base(&home.join(base));
    }
}

fn migrate_base(base: &Path) {
    let new = base.join(NAME);
    if exists(&new) {
        return;
    }
    let Some(old) = LEGACY.iter().map(|l| base.join(l)).find(|p| is_real_dir(p)) else {
        return;
    };
    if std::fs::rename(&old, &new).is_ok() {
        for l in LEGACY {
            let link = base.join(l);
            if !exists(&link) {
                // relative target: the link survives a moved or bind-mounted $HOME
                let _ = std::os::unix::fs::symlink(NAME, &link);
            }
        }
    }
}

fn is_real_dir(p: &Path) -> bool {
    p.symlink_metadata()
        .map(|m| m.file_type().is_dir())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests;
