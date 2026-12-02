//! The tray icon. The loop sleeps in a single wait: it wakes for the quit event, the "update options changed"
//! event, the update timer or the running `--update`, a message for the icon's window or a click, and does nothing
//! else. Nothing here ever loads a window library.

use std::path::Path;

use anyhow::{bail, Context, Result};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, TranslateMessage, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};

use super::instance::Event;
use super::{autostart, shell};
use crate::log::log;
use crate::update::launcher::Launcher;
use crate::update::options::load_options;
use crate::{i18n, icon, update};

/// Delivers the pending window messages; false after `WM_QUIT`.
fn pump_messages() -> bool {
    let mut message = MSG::default();
    // SAFETY: the standard message loop on this thread's own queue.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            if message.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    true
}

/// Whether the tray starts `--update`: the person left the check on and this build knows its version (a local
/// build has none, so there is nothing to compare).
fn updates_on(home: &Path) -> bool {
    load_options(home).check_updates && update::release::current().is_some()
}

/// Shows the icon and serves its menu until `quit` is set or "Quit" is chosen. `changed` is set by the service
/// when the person changes the update options; `home` is where they are kept. `settings_url` is the page the menu
/// opens.
pub fn run(quit: &Event, changed: &Event, home: &Path, settings_url: &str) -> Result<()> {
    let texts = i18n::current();
    let open = MenuItem::new(texts.open_settings, true, None);
    let start = CheckMenuItem::new(texts.autostart, true, autostart::is_enabled(), None);
    let leave = MenuItem::new(texts.quit, true, None);
    // Only tells the version: it cannot be chosen.
    let version = i18n::version_line(texts, crate::version());
    let about = MenuItem::new(&version, false, None);
    let menu = Menu::new();
    menu.append(&open)?;
    menu.append(&start)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&about)?;
    menu.append(&leave)?;
    let size = icon::TRAY_SIZE;
    let _icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(Icon::from_rgba(icon::rgba(size), size, size)?)
        .with_tooltip(format!("{} · {version}", texts.tooltip))
        .build()
        .context(texts.creating_tray_icon)?;

    // Without its timer the tray still works; it only never checks for updates.
    let mut launcher = match Launcher::new() {
        Ok(launcher) => Some(launcher),
        Err(e) => {
            log(home, &format!("update timer unavailable: {e:#}"));
            None
        }
    };
    if let Some(launcher) = &mut launcher {
        launcher.set_enabled(updates_on(home));
    }

    // Index 0 and 1 below; the launcher's timer and child come after them.
    let fixed = [quit.raw(), changed.raw()];
    loop {
        let mut handles = fixed.to_vec();
        if let Some(launcher) = &launcher {
            handles.extend(launcher.handles());
        }
        // SAFETY: the handles stay open for as long as the loop runs; the child's handle lives in `launcher`
        // until `on_wake` drops it.
        let woke = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if woke == WAIT_FAILED {
            let error = windows::core::Error::from_thread();
            // Only the child's handle can have gone bad; without it the same wait would fail again at once, so
            // give up the icon instead of spinning.
            if launcher.as_mut().is_some_and(Launcher::forget_child) {
                continue;
            }
            bail!("waiting for the tray's events failed: {error}");
        }
        // `WAIT_OBJECT_0 + i` is handle `i`; `WAIT_OBJECT_0 + len` is window input.
        let index = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index == 0 || !pump_messages() {
            return Ok(());
        }
        if index == 1 {
            if let Some(launcher) = &mut launcher {
                launcher.set_enabled(updates_on(home));
            }
        } else if (fixed.len()..handles.len()).contains(&index) {
            if let Some(launcher) = &mut launcher {
                launcher.on_wake(handles[index]);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => shell::open(settings_url),
                // The pointer reached the icon: the switch may have been changed in Windows meanwhile.
                TrayIconEvent::Enter { .. } => start.set_checked(autostart::is_enabled()),
                _ => {}
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *open.id() {
                shell::open(settings_url);
            } else if event.id == *start.id() {
                // The item toggled itself; make Windows agree with what it shows now.
                if autostart::set_enabled(start.is_checked()).is_err() {
                    start.set_checked(autostart::is_enabled());
                }
            } else if event.id == *leave.id() {
                return Ok(());
            }
        }
    }
}
