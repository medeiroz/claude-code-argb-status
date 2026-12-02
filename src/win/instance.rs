//! Named mutexes and private events: a single instance, and a way to wake the tray loop from another thread.

use anyhow::{Context, Result};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE};

/// Held by the one running copy of the app.
pub const MUTEX: &str = r"Local\ClaudeCodeArgbStatus.Tray";

/// Held by the `--update` process while it runs, so two never work at once.
pub const UPDATE_MUTEX: &str = r"Local\ClaudeCodeArgbStatus.Update";

/// An event private to this process; each `set` releases one wait.
pub struct Event(HANDLE);

// SAFETY: event handles may be used from any thread.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    pub fn new() -> Result<Event> {
        // SAFETY: no name, so nothing to keep alive.
        let handle = unsafe { CreateEventW(None, false, false, PCWSTR::null()) };
        handle.map(Event).context("creating an event")
    }

    pub fn set(&self) {
        // SAFETY: the handle is open while `self` lives.
        let _ = unsafe { SetEvent(self.0) };
    }

    /// Blocks until the event is set.
    pub fn wait(&self) {
        // SAFETY: the handle is open while `self` lives.
        unsafe { WaitForSingleObject(self.0, INFINITE) };
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Ownership of a single-instance name, released on drop.
pub struct Claim(HANDLE);

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `None` when another instance holds the name.
pub fn claim(name: &str) -> Option<Claim> {
    let name = HSTRING::from(name);
    // SAFETY: the name outlives the call; GetLastError is read right after it.
    unsafe {
        let handle = CreateMutexW(None, false, &name).ok()?;
        let existed = GetLastError() == ERROR_ALREADY_EXISTS;
        let claim = Claim(handle);
        (!existed).then_some(claim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claim_is_exclusive_until_dropped() {
        let name = format!(r"Local\ArgbTest.{}.claim", std::process::id());
        let first = claim(&name);
        assert!(first.is_some());
        assert!(claim(&name).is_none());
        drop(first);
        assert!(claim(&name).is_some());
    }
}
