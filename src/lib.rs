//! Lights for Claude Code sessions: rules turn hook events into effects, effects become a layer of 20 LED
//! colours sent to the SignalRGB plugin. The logic is plain; the platform parts live in `win`.

/// The version of this build: the release number when the release workflow gave one, otherwise the one in
/// `Cargo.toml`. The updater compares it with the latest GitHub release (see `update`).
pub fn version() -> &'static str {
    option_env!("APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

pub mod app;
pub mod client;
pub mod clock;
pub mod config;
pub mod engine;
pub mod event;
pub mod frame;
pub mod hookcmd;
pub mod i18n;
pub mod icon;
#[cfg(test)]
mod ico;
pub mod log;
pub mod projects;
pub mod rules;
pub mod seen;
pub mod server;
pub mod settings;
pub mod setup;
pub mod summarize;
pub mod update;
#[cfg(windows)]
pub mod win;
