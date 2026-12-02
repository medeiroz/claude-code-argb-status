//! The running program: the service and, on Windows, the tray icon.

use std::time::{Duration, Instant};

use anyhow::{bail, Result};

use crate::client;
use crate::log::log;
use crate::server::{Options, Service};
use crate::settings::Settings;

/// An older service (the Node one) may hold the port: ask it to leave, then take the port.
fn take_over(settings: &Settings) -> Result<()> {
    let port = settings.http_port;
    let Some((_, health)) = client::request(port, "GET", "/health", "", Duration::from_millis(500)) else {
        return Ok(());
    };
    if health.contains(r#""runtime":"rust""#) {
        bail!("another copy of the app is already running");
    }
    log(&settings.home, "an older service holds the port; asking it to leave");
    let _ = client::request(port, "POST", "/shutdown", "{}", Duration::from_millis(500));
    let limit = Instant::now() + Duration::from_secs(3);
    while client::listening(port) {
        if Instant::now() > limit {
            bail!("the port {port} is still taken");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// "Start with Windows" is on by default, applied once; after that the choice is the user's.
#[cfg(windows)]
fn first_run(settings: &Settings) {
    use crate::win::autostart;
    let file = settings.home.join("app.json");
    let state: serde_json::Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if state["autostartApplied"] == true {
        return;
    }
    if !autostart::is_registered() {
        if let Err(e) = autostart::set_enabled(true) {
            log(&settings.home, &format!("{e:#}"));
        }
    }
    let _ = std::fs::write(&file, serde_json::json!({ "autostartApplied": true }).to_string());
}

/// Runs until asked to quit.
#[cfg(windows)]
pub fn run() -> Result<()> {
    use std::sync::Arc;

    use crate::win::{instance, tray};

    let settings = Settings::from_env();
    // One copy per port; the port is part of the name so tests on other ports can run alongside.
    let Some(_claim) = instance::claim(&format!("{}.{}", instance::MUTEX, settings.http_port)) else {
        return Ok(());
    };
    take_over(&settings)?;
    let quit = Arc::new(instance::Event::new()?);
    let on_shutdown = {
        let quit = quit.clone();
        Box::new(move || quit.set())
    };
    // The page saving the update options wakes the tray, which rereads them.
    let changed = Arc::new(instance::Event::new()?);
    let on_update_changed = {
        let changed = changed.clone();
        Box::new(move || changed.set())
    };
    let service = Service::start(Options {
        home: settings.home.clone(),
        http_port: settings.http_port,
        udp_port: settings.udp_port,
        on_shutdown: Some(on_shutdown),
        on_update_changed: Some(on_update_changed),
    })?;
    log(&settings.home, &format!("started on port {}", settings.http_port));
    // The tests, and sessions without a desktop, run without the icon.
    if std::env::var_os("ARGB_STATUS_NO_TRAY").is_none() {
        first_run(&settings);
        if let Err(e) = tray::run(&quit, &changed, &settings.home, &format!("http://127.0.0.1:{}/", settings.http_port)) {
            // No icon is no reason to stop lighting the case.
            log(&settings.home, &format!("{e:#}"));
            quit.wait();
        }
    } else {
        quit.wait();
    }
    service.close();
    log(&settings.home, "stopped");
    Ok(())
}

#[cfg(not(windows))]
pub fn run() -> Result<()> {
    let settings = Settings::from_env();
    take_over(&settings)?;
    let (quit, quitting) = std::sync::mpsc::channel::<()>();
    let service = Service::start(Options {
        home: settings.home.clone(),
        http_port: settings.http_port,
        udp_port: settings.udp_port,
        on_update_changed: None,
        on_shutdown: Some(Box::new(move || {
            let _ = quit.send(());
        })),
    })?;
    let _ = quitting.recv();
    service.close();
    Ok(())
}
