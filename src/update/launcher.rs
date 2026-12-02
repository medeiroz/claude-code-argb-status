//! Starts the `--update` process from the tray: a few minutes after start, then once a day, and again an hour
//! after a failure that asked for a retry. It adds no thread and no polling: the timer and the running child are
//! only handles in the tray's single wait.

use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use anyhow::Result;
use windows::Win32::Foundation::HANDLE;

use crate::log::log;
use crate::settings::Settings;
use crate::update::schedule;
use crate::update::EXIT_RETRY;
use crate::win::timer::WaitableTimer;

/// From the tray's start (or the option being turned on) to the first check.
pub const FIRST_DELAY: Duration = Duration::from_secs(5 * 60);
/// Between two checks: a day plus a margin. `--update` skips a check less than a full day old, and it records the
/// check a few seconds after the timer fired (the process starts, GitHub answers); exactly a day later it would find
/// the day not quite over and the next try would be another day away.
pub const PERIOD: Duration = Duration::from_secs(schedule::DAY + PERIOD_MARGIN);
/// The margin in `PERIOD`, in seconds: ten minutes.
const PERIOD_MARGIN: u64 = 10 * 60;
/// After a failed check that may be retried today.
pub const RETRY: Duration = Duration::from_secs(60 * 60);

/// The delay before trying again, for the exit code of `--update` (`None` when it gave none): only `EXIT_RETRY` asks
/// for one.
pub fn retry_delay(code: Option<i32>) -> Option<Duration> {
    (code == Some(EXIT_RETRY)).then_some(RETRY)
}

pub struct Launcher {
    timer: WaitableTimer,
    enabled: bool,
    /// The running `--update`, until the tray sees it exit. Never killed: it may be in the middle of an install.
    child: Option<Child>,
    /// Where `app.log` is; nothing else here needs the settings.
    home: PathBuf,
}

impl Launcher {
    pub fn new() -> Result<Launcher> {
        Ok(Launcher { timer: WaitableTimer::new()?, enabled: false, child: None, home: Settings::from_env().home })
    }

    /// Turning on arms the first check; turning off cancels the timer. A running `--update` is left to finish either
    /// way.
    pub fn set_enabled(&mut self, on: bool) {
        if on && !self.enabled {
            self.arm(FIRST_DELAY);
        } else if !on && self.enabled {
            self.timer.cancel();
        }
        self.enabled = on;
    }

    /// What the tray waits on: the timer and, while it runs, the child.
    pub fn handles(&self) -> Vec<HANDLE> {
        let mut handles = vec![self.timer.raw()];
        if let Some(child) = &self.child {
            handles.push(HANDLE(child.as_raw_handle()));
        }
        handles
    }

    /// Called with the handle from `handles()` that woke the tray.
    pub fn on_wake(&mut self, handle: HANDLE) {
        if handle == self.timer.raw() {
            if !self.enabled {
                return;
            }
            self.arm(PERIOD);
            if !self.child_running() {
                self.start();
            }
        } else if self.child.as_ref().map(|c| HANDLE(c.as_raw_handle())) == Some(handle) {
            self.child_exited();
        }
    }

    /// Lets go of a child that can no longer be waited on, so a broken handle does not make every wait fail. The
    /// process itself is left alone.
    pub fn forget_child(&mut self) -> bool {
        self.child.take().is_some()
    }

    fn child_running(&mut self) -> bool {
        match &mut self.child {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn start(&mut self) {
        // The tray has no console to share; the child writes its own log.
        let started = std::env::current_exe()
            .and_then(|exe| Command::new(exe).arg("--update").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
        match started {
            Ok(child) => self.child = Some(child),
            Err(e) => {
                self.child = None;
                log(&self.home, &format!("cannot start the update check: {e}"));
            }
        }
    }

    fn child_exited(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                if let Some(delay) = retry_delay(status.code()) {
                    if self.enabled {
                        self.arm(delay);
                    }
                }
            }
            // Signalled but not finished cannot happen; keep it to be safe.
            Ok(None) => self.child = Some(child),
            Err(e) => log(&self.home, &format!("cannot read the update check's exit code: {e}")),
        }
    }

    fn arm(&self, after: Duration) {
        if let Err(e) = self.timer.arm(after) {
            log(&self.home, &format!("cannot schedule the update check: {e:#}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_retry_exit_code_rearms_the_timer() {
        assert_eq!(retry_delay(Some(0)), None);
        assert_eq!(retry_delay(Some(1)), None);
        assert_eq!(retry_delay(None), None);
        assert_eq!(retry_delay(Some(EXIT_RETRY)), Some(RETRY));
        assert_eq!(retry_delay(Some(2)), Some(RETRY));
    }

    #[test]
    fn the_first_delay_and_the_retry_are_five_minutes_and_an_hour() {
        assert_eq!(FIRST_DELAY, Duration::from_secs(300));
        assert_eq!(RETRY, Duration::from_secs(3_600));
    }

    #[test]
    fn the_period_is_a_little_longer_than_the_day_update_waits_for() {
        let day = Duration::from_secs(schedule::DAY);
        assert!(PERIOD > day, "a timer firing a moment early would skip a whole day");
        assert!(PERIOD - day >= Duration::from_secs(5 * 60), "margin of at least a few minutes");
        assert!(PERIOD - day <= Duration::from_secs(60 * 60), "still about once a day");
    }

    #[test]
    fn without_a_child_only_the_timer_is_waited_on() {
        let mut launcher = Launcher::new().unwrap();
        assert_eq!(launcher.handles(), vec![launcher.timer.raw()]);
        launcher.set_enabled(true);
        launcher.set_enabled(false);
        assert!(!launcher.timer.wait_ms(0), "turning off cancels the timer");
        assert_eq!(launcher.handles().len(), 1);
    }

    #[test]
    fn a_finished_child_is_dropped_from_the_wait_when_it_wakes_the_tray() {
        let mut launcher = Launcher::new().unwrap();
        launcher.set_enabled(true);
        let mut child = Command::new("cmd").args(["/C", "exit 2"]).spawn().unwrap();
        let _ = child.wait();
        launcher.child = Some(child);
        let handles = launcher.handles();
        assert_eq!(handles.len(), 2);
        launcher.on_wake(handles[1]);
        assert_eq!(launcher.handles().len(), 1);
    }

    #[test]
    fn forgetting_a_child_leaves_only_the_timer() {
        let mut launcher = Launcher::new().unwrap();
        assert!(!launcher.forget_child(), "nothing to forget");
        let mut quick = Command::new("cmd").args(["/C", "exit 0"]).spawn().unwrap();
        let _ = quick.wait();
        launcher.child = Some(quick);
        assert_eq!(launcher.handles().len(), 2);
        assert!(launcher.forget_child());
        assert_eq!(launcher.handles().len(), 1);
    }
}
