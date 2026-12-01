//! "Start with Windows": a value under the current user's `Run` key, with the same on/off switch that Task
//! Manager and Settings use for startup apps.

use std::path::Path;

use anyhow::{Context, Result};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

/// The value's name; the installer uses the same one.
pub const NAME: &str = "ClaudeCodeArgbStatus";
const VALUE: PCWSTR = w!("ClaudeCodeArgbStatus");

/// Where the entry lives; the tests point it at scratch keys.
#[derive(Clone, Copy)]
struct Keys {
    run: PCWSTR,
    /// Where Task Manager and Settings record that an entry is switched off.
    approved: PCWSTR,
}

const WINDOWS: Keys = Keys {
    run: w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
    approved: w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
};

/// The command Windows runs at logon.
pub fn command(exe: &Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

/// The entry exists, even if the user switched it off in Windows.
pub fn is_registered() -> bool {
    WINDOWS.is_registered()
}

/// Windows will run the app at the next logon.
pub fn is_enabled() -> bool {
    WINDOWS.is_enabled()
}

/// Turning it on also undoes a switch-off made in Windows.
pub fn set_enabled(on: bool) -> Result<()> {
    WINDOWS.set_enabled(on)
}

impl Keys {
    fn is_registered(&self) -> bool {
        // SAFETY: only asks whether the value exists; no output buffers.
        let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, self.run, VALUE, RRF_RT_REG_SZ, None, None, None) };
        result == ERROR_SUCCESS
    }

    fn is_enabled(&self) -> bool {
        self.is_registered() && !self.is_switched_off()
    }

    /// Task Manager and Settings leave the entry in place and mark it in a second key: an odd first byte means
    /// off. No mark means on.
    fn is_switched_off(&self) -> bool {
        let mut data = [0u8; 12];
        let mut size = data.len() as u32;
        // SAFETY: `data` is `size` bytes long and outlives the call.
        let result = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, self.approved, VALUE, RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr().cast()), Some(&mut size))
        };
        result == ERROR_SUCCESS && data[0] & 1 == 1
    }

    fn set_enabled(&self, on: bool) -> Result<()> {
        if on {
            let exe = std::env::current_exe().context("finding the program's own path")?;
            let data = HSTRING::from(command(&exe));
            let bytes = (data.len() as u32 + 1) * 2; // UTF-16 including the NUL
            // SAFETY: `data` outlives the call and is `bytes` long.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, self.run, VALUE, REG_SZ.0, Some(data.as_ptr().cast()), bytes) }
                .ok()
                .and_then(|()| delete(self.approved))
                .context("turning start with Windows on")
        } else {
            delete(self.run).context("turning start with Windows off")
        }
    }
}

/// Removes our value from `key`; a missing one is fine.
fn delete(key: PCWSTR) -> windows::core::Result<()> {
    // SAFETY: constant, NUL-terminated names.
    let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, VALUE) };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    result.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{RegDeleteTreeW, REG_BINARY};

    #[test]
    fn command_quotes_the_path_and_starts_hidden() {
        assert_eq!(command(Path::new(r"C:\A B\x.exe")), r#""C:\A B\x.exe" --tray"#);
    }

    /// Keys of its own for one test, removed when it ends.
    struct Scratch {
        root: PCWSTR,
        keys: Keys,
    }

    impl Scratch {
        fn new(name: &str) -> Self {
            // Leaked: `Keys` borrows its paths for the whole program.
            let path = |text: &str| PCWSTR(Box::leak(Box::new(HSTRING::from(text))).as_ptr());
            let root = format!(r"Software\argb-autostart-test-{}-{name}", std::process::id());
            Scratch { root: path(&root), keys: Keys { run: path(&format!(r"{root}\Run")), approved: path(&format!(r"{root}\Approved")) } }
        }

        /// Writes what Windows stores: a flag byte and eleven more.
        fn flag(&self, first: u8) {
            let mut data = [0u8; 12];
            data[0] = first;
            // SAFETY: `data` outlives the call and its length is passed.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, self.keys.approved, VALUE, REG_BINARY.0, Some(data.as_ptr().cast()), data.len() as u32) }
                .ok()
                .unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            // SAFETY: removes only this test's own key.
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, self.root) };
        }
    }

    #[test]
    fn enabling_and_disabling() {
        let scratch = Scratch::new("toggle");
        assert!(!scratch.keys.is_enabled());
        scratch.keys.set_enabled(true).unwrap();
        assert!(scratch.keys.is_enabled());
        scratch.keys.set_enabled(false).unwrap();
        assert!(!scratch.keys.is_enabled());
    }

    #[test]
    fn switched_off_in_windows_reads_as_off() {
        let scratch = Scratch::new("off");
        scratch.keys.set_enabled(true).unwrap();
        for (flag, on) in [(2, true), (3, false), (6, true), (7, false)] {
            scratch.flag(flag);
            assert_eq!(scratch.keys.is_enabled(), on, "flag {flag}");
            // Still registered, so the first run leaves the user's choice alone.
            assert!(scratch.keys.is_registered(), "flag {flag}");
        }
    }

    #[test]
    fn enabling_undoes_a_switch_off_made_in_windows() {
        let scratch = Scratch::new("again");
        scratch.keys.set_enabled(true).unwrap();
        scratch.flag(3);
        scratch.keys.set_enabled(true).unwrap();
        // SAFETY: only asks whether the value exists; no output buffers.
        let flag = unsafe { RegGetValueW(HKEY_CURRENT_USER, scratch.keys.approved, VALUE, RRF_RT_REG_BINARY, None, None, None) };
        assert_eq!(flag, ERROR_FILE_NOT_FOUND, "the switch-off is gone");
        assert!(scratch.keys.is_enabled());
    }
}
