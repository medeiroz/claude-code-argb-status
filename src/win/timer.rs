//! A one-shot waitable timer, to sleep until a moment in the same wait as everything else.

use std::time::Duration;

use anyhow::{Context, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer, WaitForSingleObject,
};

/// An anonymous auto-reset timer: one firing releases one wait.
pub struct WaitableTimer(HANDLE);

// SAFETY: timer handles may be used from any thread.
unsafe impl Send for WaitableTimer {}
unsafe impl Sync for WaitableTimer {}

impl WaitableTimer {
    pub fn new() -> Result<WaitableTimer> {
        // SAFETY: no attributes and a null name are valid; auto-reset (`false`).
        let handle = unsafe { CreateWaitableTimerW(None, false, PCWSTR::null()) };
        handle.map(WaitableTimer).context("creating the waitable timer")
    }

    /// Fires once after `after`; arming again replaces the earlier delay.
    pub fn arm(&self, after: Duration) -> Result<()> {
        // A negative due time is relative, in 100 ns units.
        let ticks = i64::try_from(after.as_nanos() / 100).unwrap_or(i64::MAX);
        let due = -ticks;
        // SAFETY: the handle is open while `self` lives and `due` outlives the call;
        // no period, no completion routine.
        unsafe { SetWaitableTimer(self.0, &due, 0, None, None, false) }?;
        Ok(())
    }

    /// Disarms the timer and drops a firing nobody waited for yet.
    pub fn cancel(&self) {
        // SAFETY: the handle is open while `self` lives.
        let _ = unsafe { CancelWaitableTimer(self.0) };
        self.wait_ms(0);
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }

    /// Waits at most `ms`; true when the timer fired.
    pub fn wait_ms(&self, ms: u32) -> bool {
        // SAFETY: the handle is open while `self` lives.
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}

impl Drop for WaitableTimer {
    fn drop(&mut self) {
        // SAFETY: closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn it_fires_once_after_the_delay() {
        let timer = WaitableTimer::new().unwrap();
        timer.arm(Duration::from_millis(30)).unwrap();
        assert!(timer.wait_ms(1000));
        assert!(!timer.wait_ms(0), "one-shot and auto-reset");
    }

    #[test]
    fn cancel_prevents_the_firing() {
        let timer = WaitableTimer::new().unwrap();
        timer.arm(Duration::from_millis(30)).unwrap();
        timer.cancel();
        assert!(!timer.wait_ms(200));
    }

    #[test]
    fn arming_again_replaces_the_first_delay() {
        let timer = WaitableTimer::new().unwrap();
        timer.arm(Duration::from_secs(10)).unwrap();
        timer.arm(Duration::from_millis(30)).unwrap();
        let start = Instant::now();
        assert!(timer.wait_ms(1000));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
