//! Which theme is active (`.theme_state` on the Windows side) and which was the last non-classic one.

use crate::ctx::{CLASSIC, Ctx, DEFAULT, write};
use crate::palette::palettes;

fn trimmed(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
}

pub fn current(ctx: &Ctx) -> String {
    if let Some(n) = trimmed(&ctx.state_file()) {
        if palettes(ctx).contains(&n) {
            return n;
        }
    }
    if let Some(legacy) = trimmed(&ctx.legacy_state_file()) {
        return if legacy == "off" { CLASSIC } else { DEFAULT }.to_string();
    }
    DEFAULT.to_string()
}

pub fn set_state(ctx: &Ctx, name: &str) -> anyhow::Result<()> {
    // never create a directory under /mnt (a missing Windows profile means "not WSL", not "make it")
    if !ctx.winhome.starts_with("/mnt") {
        std::fs::create_dir_all(&ctx.winhome)?;
    }
    write(ctx.state_file(), name)?;
    // compatibility with the old on/off readers
    write(
        ctx.legacy_state_file(),
        if name == CLASSIC { "off" } else { "on" },
    )
}

pub fn last_theme(ctx: &Ctx) -> String {
    match trimmed(&ctx.last_file()) {
        Some(n) if palettes(ctx).contains(&n) => n,
        _ => DEFAULT.to_string(),
    }
}
