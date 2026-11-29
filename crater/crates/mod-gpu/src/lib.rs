//! Modo GPU / Modo QWEN screens, ported as-is from the standalone `modo` TUI.
//! The GPU clock lock stays in the elevated daemon; nothing here touches it directly.

pub mod app;
pub mod gpu;
pub mod nvidia;
pub mod pstates;
pub mod qwen;
pub mod renders;
pub mod screen;
mod ui;
pub mod winpath;

pub use app::{App, Msg, Popup, Shared, Tab, spawn_workers};
pub use ui::theme::Theme;

/// Colors of the theme in use (the built-in ones without the theme engine), for screens outside this crate.
pub fn active_theme() -> Theme {
    ui::theme::engine_build_dir()
        .and_then(|build| ui::theme::load_engine(&build))
        .map_or(Theme::GPU, |engine| engine.for_tab(false))
}
