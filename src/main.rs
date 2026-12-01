//! Shows what Claude Code sessions are doing on the case's ARGB lights.
//!
//! No argument or `--tray`: the service and the tray icon. `hook`: the command hook of the Claude Code plugin.
//! `setup` and `unsetup`: register and remove the plugins (run by the installer).

#![cfg_attr(not(test), windows_subsystem = "windows")]

use argb_status::{app, clock, hookcmd, log, settings::Settings, setup};

fn main() {
    let started = clock::now_ms();
    match std::env::args().nth(1).as_deref() {
        Some("hook") => hookcmd::run(started),
        Some("setup") => setup::run_setup(),
        Some("unsetup") => setup::run_unsetup(),
        _ => {
            if let Err(e) = app::run() {
                log::log(&Settings::from_env().home, &format!("fatal error: {e:#}"));
                std::process::exit(1);
            }
        }
    }
}
