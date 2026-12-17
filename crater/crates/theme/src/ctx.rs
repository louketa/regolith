//! Paths and environment of one engine run (everything the Python module kept in globals).

use anyhow::Context;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

pub const DEFAULT: &str = "cyberpunk";
pub const CLASSIC: &str = "classic";

#[derive(Clone, Debug)]
pub struct Ctx {
    /// `~/.config/theme` (or `$THEME_ROOT`): palettes/, templates/, build/.
    pub root: PathBuf,
    pub home: PathBuf,
    /// Where WezTerm and the theme state live: `$WINHOME`, the Windows profile in WSL, `$HOME` on native Linux.
    pub winhome: PathBuf,
    pub build: PathBuf,
}

impl Ctx {
    pub fn from_env() -> anyhow::Result<Ctx> {
        let home = PathBuf::from(std::env::var_os("HOME").context("HOME não definido")?);
        let root = std::env::var_os("THEME_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config/theme"));
        let winhome = std::env::var_os("WINHOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| crate::env::default_winhome(&home));
        Ok(Ctx {
            build: root.join("build"),
            root,
            home,
            winhome,
        })
    }

    pub fn state_file(&self) -> PathBuf {
        self.winhome.join(".theme_state")
    }
    pub fn legacy_state_file(&self) -> PathBuf {
        self.winhome.join(".cyber_state")
    }
    pub fn last_file(&self) -> PathBuf {
        self.build.join(".last_theme")
    }
    pub fn wez_theme_file(&self) -> PathBuf {
        self.winhome.join(".wezterm_theme.lua")
    }
    /// Written by WezTerm every time it (re)loads its config: `<theme> <nonce>`. Only exists with a WezTerm that supports it.
    pub fn ack_file(&self) -> PathBuf {
        self.winhome.join(".theme_ack")
    }
    pub fn wez_themes_dir(&self) -> PathBuf {
        self.winhome.join(".wezterm_themes")
    }
    pub fn build_dir(&self, name: &str) -> PathBuf {
        self.build.join(name)
    }
}

/// Writes `text`, creating parent directories (the Python `write`).
pub fn write(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> anyhow::Result<()> {
    let path = path.as_ref();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("gravando {}", path.display()))
}

/// Like [`write`], but readers never see a half-written file: writes `<path>.tmp` and renames it over `path`.
/// For files other programs watch and re-read on their own schedule (WezTerm's theme files).
pub fn write_atomic(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> anyhow::Result<()> {
    let path = path.as_ref();
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("theme")
    ));
    write(&tmp, text)?;
    std::fs::rename(&tmp, path).with_context(|| format!("renomeando para {}", path.display()))
}

/// [`write_atomic`] only when the content differs: untouched files keep their mtime and nobody reloads for nothing.
pub fn write_atomic_if_changed(
    path: impl AsRef<Path>,
    text: impl AsRef<[u8]>,
) -> anyhow::Result<()> {
    let path = path.as_ref();
    if std::fs::read(path).is_ok_and(|old| old == text.as_ref()) {
        return Ok(());
    }
    write_atomic(path, text)
}

pub fn read(path: impl AsRef<Path>) -> anyhow::Result<String> {
    let path = path.as_ref();
    std::fs::read_to_string(path).with_context(|| format!("lendo {}", path.display()))
}

/// `shutil.which`: first executable regular file named `name` on PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

static T0: OnceLock<Instant> = OnceLock::new();

/// `THEME_TRACE=1`: prints to stderr how long (ms since the first call) each stage of a run took.
pub fn trace(stage: &str) {
    let t0 = T0.get_or_init(Instant::now);
    if std::env::var_os("THEME_TRACE").is_some_and(|v| !v.is_empty()) {
        eprintln!(
            "[trace] {:>8.1} ms  {stage}",
            t0.elapsed().as_secs_f64() * 1000.0
        );
    }
}
