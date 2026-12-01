//! Opens an address in the default browser.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn open(url: &str) {
    let url = HSTRING::from(url);
    // SAFETY: the strings outlive the call; the result only says whether it worked, which nobody can act on.
    unsafe {
        ShellExecuteW(None, w!("open"), &url, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}
