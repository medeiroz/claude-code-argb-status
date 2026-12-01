//! `argb-status hook`: the command hook. Reads the event from the standard input, hands the summary to the
//! service and, if the service is not running, starts the app and tries again for up to two seconds.
//! It only observes: it never writes anything, never fails, and always leaves with 0.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::client;
use crate::event::Event;
use crate::settings::Settings;
use crate::summarize::{summarize, HookInput};

const MAX_INPUT: u64 = 8 * 1024 * 1024;

/// A child inherits every inheritable handle, the pipes of this hook's own standard streams included. The app
/// would then hold them open for as long as it runs, and whoever waits for the end of the hook's output (a test,
/// a harness) would wait for the app too.
#[cfg(windows)]
fn do_not_pass_on_our_pipes() {
    use std::ffi::c_void;
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    // STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE: -10, -11, -12.
    for which in [-10_i32, -11, -12] {
        // SAFETY: plain calls on this process' own standard handles; an invalid one just makes them fail.
        unsafe {
            let handle = GetStdHandle(which as u32);
            if !handle.is_null() && handle as isize != -1 {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// Starts the app (`--tray`) apart from this process, and from the Claude Code process group and job when the
/// system lets it; otherwise it would die with them.
pub fn start_app() {
    #[cfg(windows)]
    do_not_pass_on_our_pipes();
    let Ok(exe) = std::env::current_exe() else { return };
    let spawn = |flags: u32| {
        let mut command = Command::new(&exe);
        command.arg("--tray").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(flags);
        }
        #[cfg(not(windows))]
        let _ = flags;
        command.spawn()
    };
    // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW, then with CREATE_BREAKAWAY_FROM_JOB.
    const APART: u32 = 0x0000_0008 | 0x0000_0200 | 0x0800_0000;
    const BREAKAWAY: u32 = 0x0100_0000;
    let _ = spawn(APART | BREAKAWAY).or_else(|_| spawn(APART));
}

fn deliver(port: u16, event: &Event) -> bool {
    let body = serde_json::to_string(event).unwrap_or_default();
    client::request(port, "POST", "/event", &body, Duration::from_millis(600)).is_some_and(|(status, _)| status == 204)
}

/// `started_ms` is when this process began: the time the event is dated.
pub fn run(started_ms: i64) {
    let settings = Settings::from_env();
    let mut input = Vec::new();
    if std::io::stdin().take(MAX_INPUT).read_to_end(&mut input).is_err() {
        return;
    }
    let Ok(parsed) = serde_json::from_slice::<HookInput>(&input) else { return };
    let event = summarize(&parsed, started_ms);
    if !event.is_hook() {
        return;
    }
    if deliver(settings.http_port, &event) || event.event == "SessionEnd" {
        return;
    }
    start_app();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(100));
        if deliver(settings.http_port, &event) {
            break;
        }
    }
}
