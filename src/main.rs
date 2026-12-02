//! Shows what Claude Code sessions are doing on the case's ARGB lights.
//!
//! No argument or `--tray`: the service and the tray icon. `hook`: the command hook of the Claude Code plugin.
//! `setup` and `unsetup`: register and remove the plugins (run by the installer). `--update`: the short-lived
//! process the tray starts once a day to look for a new release (`--update --now`: asked by the person).

#![cfg_attr(not(test), windows_subsystem = "windows")]

use argb_status::{app, clock, hookcmd, log, settings::Settings, setup};

fn main() {
    let started = clock::now_ms();
    match std::env::args().nth(1).as_deref() {
        Some("hook") => hookcmd::run(started),
        Some("setup") => setup::run_setup(),
        Some("unsetup") => setup::run_unsetup(),
        Some("--update") => {
            let now = std::env::args().nth(2).as_deref() == Some("--now");
            // The exit code is what the tray reads to decide whether to try again in an hour.
            std::process::exit(update(now));
        }
        _ => {
            if let Err(e) = app::run() {
                log::log(&Settings::from_env().home, &format!("fatal error: {e:#}"));
                std::process::exit(1);
            }
        }
    }
}

#[cfg(windows)]
fn update(now: bool) -> i32 {
    use argb_status::update;
    match if now { update::run_now() } else { update::run() } {
        Ok(code) => code,
        Err(e) => {
            log::log(&Settings::from_env().home, &format!("update: fatal error: {e:#}"));
            1
        }
    }
}

/// There is nothing to update outside Windows (the installer is a Windows one).
#[cfg(not(windows))]
fn update(_now: bool) -> i32 {
    0
}
