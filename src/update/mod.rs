//! Self-update from GitHub releases. This part is pure logic (no network, no windows): the pieces that talk to the
//! system are added next to it, behind `cfg(windows)`.

#[cfg(windows)]
pub mod launcher;
pub mod options;
pub mod release;
pub mod schedule;

/// Exit code of `--update` asking the tray to try again in an hour (the network was down, not a real failure).
pub const EXIT_RETRY: i32 = 2;
