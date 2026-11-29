//! The `theme` engine: one palette file in, the colors of every tool out.
//! A Rust port of the original Python engine; the CLI and every generated file keep the same contract.

pub mod color;
pub mod ctx;
pub mod desktop;
pub mod env;
pub mod generate;
pub mod install;
pub mod lua;
pub mod palette;
pub mod reload;
pub mod state;
pub mod template;

pub use ctx::Ctx;
