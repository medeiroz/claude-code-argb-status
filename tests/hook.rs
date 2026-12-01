//! The `hook` command, run as Claude Code runs it: a process fed through the standard input.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::http::{free_port, get, request, until};
use common::temp_dir;
use serde_json::{json, Value};

struct Environment {
    home: std::path::PathBuf,
    http_port: u16,
    udp_port: u16,
}

impl Environment {
    fn new() -> Environment {
        Environment { home: temp_dir(), http_port: free_port(), udp_port: free_port() }
    }

    /// Runs the hook with `input`; returns the exit code and everything it printed.
    fn hook(&self, input: &[u8]) -> (Option<i32>, Vec<u8>) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_argb-status"))
            .arg("hook")
            .env("ARGB_STATUS_HOME", &self.home)
            .env("ARGB_STATUS_HTTP_PORT", self.http_port.to_string())
            .env("ARGB_STATUS_UDP_PORT", self.udp_port.to_string())
            // The app the hook starts runs without the tray icon, which would also flash on this desktop.
            .env("ARGB_STATUS_NO_TRAY", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        (output.status.code(), [output.stdout, output.stderr].concat())
    }

    fn up(&self) -> bool {
        request(self.http_port, "GET", "/health", None, &[]).is_ok()
    }
}

impl Drop for Environment {
    /// The hook leaves the service running on its own: stop it.
    fn drop(&mut self) {
        let _ = request(self.http_port, "POST", "/shutdown", Some(b"{}"), &[]);
    }
}

#[test]
fn starts_the_service_when_needed_delivers_the_event_and_stays_silent() {
    let env = Environment::new();
    let input = json!({ "hook_event_name": "PermissionRequest", "session_id": "s9", "tool_name": "Bash", "cwd": "C:/a" });
    let (code, output) = env.hook(input.to_string().as_bytes());
    assert_eq!((code, output), (Some(0), Vec::new()));
    // The service has to outlive the hook that started it.
    until(|| env.up() && get(env.http_port, "/state").json()["sessions"][0]["effect"] == "attention");
    let state: Value = get(env.http_port, "/state").json();
    assert_eq!(state["sessions"][0]["session"], "s9");
    assert_eq!(state["received"]["command"], 1);
}

#[test]
fn closing_a_session_does_not_start_the_service() {
    let env = Environment::new();
    let (code, output) = env.hook(json!({ "hook_event_name": "SessionEnd", "session_id": "s9" }).to_string().as_bytes());
    assert_eq!((code, output), (Some(0), Vec::new()));
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!env.up());
}

#[test]
fn unreadable_input_never_disturbs_claude_code() {
    let env = Environment::new();
    for input in [&b"isto nao e json"[..], b"", b"[1,2]", b"\xff\xfe"] {
        assert_eq!(env.hook(input), (Some(0), Vec::new()));
    }
    assert!(!env.up(), "nothing to deliver, so nothing is started");
}
