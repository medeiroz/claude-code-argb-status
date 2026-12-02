//! The tray icon. The loop sleeps in a single wait: it wakes for the quit event, a message for the icon's window
//! or a click, and does nothing else. Nothing here ever loads a window library.

use anyhow::{Context, Result};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, TranslateMessage, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};

use super::instance::Event;
use super::{autostart, shell};
use crate::{i18n, icon};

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

/// Shows the icon and serves its menu until `quit` is set or "Quit" is chosen. `settings_url` is the page the
/// menu opens.
pub fn run(quit: &Event, settings_url: &str) -> Result<()> {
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

    let handles = [quit.raw()];
    loop {
        // SAFETY: the handle stays open for as long as the loop runs.
        let woke = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if woke.0 == WAIT_OBJECT_0.0 || !pump_messages() {
            return Ok(());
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
