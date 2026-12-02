mod common;

use std::time::Duration;

use argb_status::config::defaults;
use argb_status::server::{Options, Service};
use common::http::{free_port, get, post, put, request, until, Receiver, Running};
use common::temp_dir;
use serde_json::{json, Value};

/// Steady colours for the tests: a blink this slow stays lit the whole test.
fn steady() -> Value {
    let mut effects = defaults()["effects"].clone();
    for e in effects.as_array_mut().unwrap() {
        e["style"] = json!("blink");
        e["periodMs"] = json!(60_000);
        e["times"] = json!(1);
    }
    json!({ "effects": effects })
}

fn start() -> Running {
    Running::start(temp_dir(), Some(&steady()))
}

/// What Claude Code delivers to an HTTP hook: the whole event, with the conversation's content.
fn hook_input(name: &str, extra: Value) -> Value {
    let mut base = json!({ "hook_event_name": name, "session_id": "h1", "cwd": "C:/a", "tool_name": "Bash",
        "tool_input": { "command": "segredo-comando" }, "transcript_path": "segredo-caminho" });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    base
}

#[test]
fn an_event_reaches_the_lights_and_silence_follows_when_it_is_cleared() {
    let s = start();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(s.lights.count(), 0, "nothing to say, nothing sent");

    assert_eq!(s.send("PermissionRequest", json!({ "tool": "Bash" })).status, 204);
    until(|| s.lights.count() > 0);
    assert!(s.lights.packets()[0].starts_with("CARG1:500:590a00ff"), "{}", s.lights.packets()[0]);

    s.send("PostToolUse", json!({ "tool": "Bash" }));
    std::thread::sleep(Duration::from_millis(100));
    let count = s.lights.count();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(s.lights.count(), count);
}

#[test]
fn reports_the_sessions_it_is_following() {
    let s = start();
    s.send("StopFailure", json!({}));
    assert_eq!(s.state()["sessions"][0]["effect"], "error");
}

#[test]
fn says_which_program_is_answering() {
    let s = start();
    assert_eq!(get(s.port, "/health").json(), json!({ "ok": true, "app": "argb-status", "runtime": "rust", "version": argb_status::version(), "canUpdate": can_check() }));
}

#[test]
fn tells_the_page_which_version_is_running() {
    let s = start();
    let version = get(s.port, "/config").json()["version"].clone();
    assert_eq!(version, argb_status::version());
    assert!(version.as_str().is_some_and(|v| v.split('.').count() == 3), "{version}");
    // The page has a place to show it, and fills it from the answer.
    let page = get(s.port, "/").text;
    assert!(page.contains(r#"id="version""#) && page.contains("data.version"));
}

#[test]
fn remembers_the_tools_and_folders_it_has_seen_even_after_restarting() {
    let s = start();
    s.send("PostToolUse", json!({ "tool": "mcp__notion__search", "cwd": "C:/projeto" }));
    s.send("PostToolUse", json!({ "tool": "Bash", "cwd": "C:/projeto" }));
    s.send("PostToolUse", json!({ "tool": "Bash", "cwd": "C:/projeto" }));
    // A form's server name is not a tool.
    s.send("Elicitation", json!({ "tool": "servidor", "cwd": "C:/outro" }));
    let expected = json!({ "tools": ["Bash", "mcp__notion__search"], "projects": ["C:/outro", "C:/projeto"] });
    assert_eq!(get(s.port, "/config").json()["seen"], expected);

    let home = s.home.clone();
    drop(s);
    let again = Running::start(home, None);
    assert_eq!(get(again.port, "/config").json()["seen"], expected);
}

#[test]
fn tells_the_page_which_events_take_tools_or_can_repeat() {
    let s = start();
    let meta = get(s.port, "/config").json()["meta"].clone();
    let has = |list: &str, name: &str| meta[list].as_array().unwrap().iter().any(|v| v == name);
    assert!(has("events", "Stop") && has("toolEvents", "PostToolUse") && has("repeatable", "PreCompact"));
}

#[test]
fn refuses_requests_that_did_not_come_from_this_computers_own_page() {
    let s = start();
    let rebinding = request(s.port, "GET", "/state", None, &[("Host", "evil.example")]).unwrap();
    let cross_site = request(s.port, "POST", "/test", Some(b"{}"), &[("Origin", "https://evil.example")]).unwrap();
    let form = request(s.port, "POST", "/test", Some(b"effect=done"), &[("Content-Type", "text/plain")]).unwrap();
    assert_eq!([rebinding.status, cross_site.status, form.status], [403, 403, 415]);
}

#[test]
fn rejects_bad_input_without_stopping() {
    let s = start();
    assert_eq!(request(s.port, "POST", "/event", Some(b"{"), &[]).unwrap().status, 400);
    assert_eq!(request(s.port, "POST", "/event", Some(b"null"), &[]).unwrap().status, 400);
    assert_eq!(request(s.port, "POST", "/event", Some("x".repeat(300_000).as_bytes()), &[]).unwrap().status, 413);
    assert_eq!(get(s.port, "/health").status, 200);
}

#[test]
fn saves_a_configuration_and_applies_it_at_once() {
    let s = start();
    let mut body = steady();
    body["brightness"] = json!(100);
    assert_eq!(put(s.port, "/config", &body, &[]).status, 200);
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(s.home.join("config.json")).unwrap()).unwrap();
    assert_eq!(stored["brightness"], 100);
    s.send("PermissionRequest", json!({ "tool": "Bash" }));
    until(|| s.lights.count() > 0);
    assert!(s.lights.packets()[0].starts_with("CARG1:500:ff1c00ff"), "{}", s.lights.packets()[0]);
}

#[test]
fn refuses_an_invalid_configuration_and_explains() {
    let s = start();
    let reply = put(s.port, "/config", &json!({ "brightness": 900 }), &[]);
    assert_eq!(reply.status, 400);
    assert!(reply.json()["errors"][0].as_str().unwrap().contains("brightness"));
}

#[test]
fn picks_up_a_file_edited_by_hand() {
    let s = start();
    std::fs::write(s.home.join("config.json"), json!({ "brightness": 100 }).to_string()).unwrap();
    assert_eq!(get(s.port, "/config").json()["config"]["brightness"], 100);
}

#[test]
fn a_file_edited_by_hand_is_noticed_when_the_next_event_arrives() {
    let s = start();
    let mut config = steady();
    config["brightness"] = json!(100);
    std::fs::write(s.home.join("config.json"), config.to_string()).unwrap();
    s.send("PermissionRequest", json!({ "tool": "Bash" }));
    until(|| s.lights.count() > 0);
    assert!(s.lights.packets()[0].starts_with("CARG1:500:ff1c00ff"), "{}", s.lights.packets()[0]);
}

#[test]
fn previews_an_effect_on_request_even_during_quiet_hours() {
    let s = start();
    let mut config = steady();
    config["quietHours"] = json!(["00:00", "23:59"]);
    std::fs::write(s.home.join("config.json"), config.to_string()).unwrap();
    assert_eq!(post(s.port, "/test", &json!({ "effect": "done" })).status, 204);
    until(|| s.lights.count() > 0);
    assert!(s.lights.packets()[0].starts_with("CARG1:500:005900ff"), "{}", s.lights.packets()[0]);
    assert_eq!(post(s.port, "/test", &json!({ "effect": "nada" })).status, 404);
}

#[test]
fn serves_the_configuration_page() {
    let s = start();
    let page = get(s.port, "/");
    assert_eq!(page.status, 200);
    assert!(page.text.contains("<title>Luzes do Claude Code</title>"));
}

#[test]
fn a_second_copy_cannot_take_the_same_port() {
    let s = start();
    let other = Service::start(Options { home: s.home.clone(), http_port: s.port, udp_port: s.lights.port, on_shutdown: None, on_update_changed: None });
    assert_eq!(other.err().map(|e| e.kind()), Some(std::io::ErrorKind::AddrInUse));
}

// ---------- hooks delivered by HTTP ----------

#[test]
fn takes_the_hook_input_straight_from_claude_code_answers_nothing_and_keeps_no_content() {
    let s = start();
    let body = hook_input("PermissionRequest", json!({ "prompt": "segredo-mensagem" }));
    let reply = post(s.port, "/hook", &body);
    // Any text in the answer would be read by Claude Code as a decision or an error.
    assert_eq!((reply.status, reply.text.as_str()), (204, ""));
    until(|| s.lights.count() > 0);
    assert!(s.lights.packets()[0].starts_with("CARG1:500:590a00ff"));
    let stored = std::fs::read_to_string(s.home.join("seen.json")).unwrap();
    for text in [get(s.port, "/state").text, get(s.port, "/config").text, stored] {
        assert!(!text.contains("segredo"), "{text}");
    }
}

#[test]
fn the_answer_delivered_by_http_ends_the_wait_even_with_a_very_large_result() {
    let s = start();
    post(s.port, "/hook", &hook_input("PermissionRequest", json!({})));
    let big = hook_input("PostToolUse", json!({ "tool_response": "x".repeat(2_000_000) }));
    assert_eq!(post(s.port, "/hook", &big).status, 204);
    assert_eq!(s.state()["sessions"][0]["effect"], Value::Null);
}

#[test]
fn a_hook_the_service_cannot_read_never_turns_into_an_error_in_the_conversation() {
    let s = start();
    for body in ["{", "null", "[1]", r#"{"tool_input":1}"#] {
        assert_eq!(request(s.port, "POST", "/hook", Some(body.as_bytes()), &[]).unwrap().status, 204, "{body}");
    }
    assert_eq!(get(s.port, "/health").status, 200);
}

#[test]
fn a_hook_larger_than_the_limit_is_read_to_the_end_and_answered() {
    let s = start();
    let mut body = br#"{"hook_event_name":"Stop","session_id":"big","tool_response":""#.to_vec();
    body.extend(std::iter::repeat_n(b'x', 70 * 1024 * 1024));
    body.extend_from_slice(br#""}"#);
    let reply = request(s.port, "POST", "/hook", Some(&body), &[]).expect("no reset in the middle of the upload");
    assert_eq!((reply.status, reply.text.as_str()), (204, ""));
    assert_eq!(get(s.port, "/health").status, 200);
}

#[test]
fn other_sites_cannot_post_hooks() {
    let s = start();
    let body = hook_input("Stop", json!({})).to_string();
    let cross_site = request(s.port, "POST", "/hook", Some(body.as_bytes()), &[("Origin", "https://evil.example")]).unwrap();
    let rebinding = request(s.port, "POST", "/hook", Some(body.as_bytes()), &[("Host", "evil.example")]).unwrap();
    assert_eq!([cross_site.status, rebinding.status], [403, 403]);
}

#[test]
fn counts_how_the_events_arrived() {
    let s = start();
    s.send("SessionStart", json!({}));
    post(s.port, "/hook", &hook_input("Stop", json!({})));
    request(s.port, "POST", "/hook", Some(b"{"), &[]).unwrap();
    assert_eq!(s.state()["received"], json!({ "command": 1, "http": 1 }));
}

// ---------- the lights' clock ----------

#[test]
fn the_lights_clock_only_runs_while_something_is_playing_and_wakes_up_again() {
    let s = start();
    assert!(s.idle());
    for turn in 1..=2 {
        let before = s.lights.count();
        s.send("PermissionRequest", json!({ "tool": "Bash" }));
        until(|| s.lights.count() > before);
        assert!(!s.idle(), "round {turn}");
        s.send("PostToolUse", json!({ "tool": "Bash" }));
        until(|| s.idle());
    }
}

#[test]
fn the_clock_stops_by_itself_when_an_effect_or_a_preview_ends() {
    let s = start();
    let mut short = defaults()["effects"].clone();
    for e in short.as_array_mut().unwrap() {
        e["times"] = json!(1);
        e["periodMs"] = json!(200);
    }
    post(s.port, "/test", &json!({ "effect": "done", "config": { "effects": short } }));
    until(|| s.lights.count() > 0);
    until(|| s.idle());
    std::fs::write(s.home.join("config.json"), json!({ "effects": short }).to_string()).unwrap();
    s.send("Stop", json!({}));
    assert!(!s.idle());
    until(|| s.idle());
}

// ---------- the user's file is never destroyed by the page ----------

fn original() -> Value {
    json!({ "brightness": 40 })
}

fn with_original() -> Running {
    Running::start(temp_dir(), Some(&original()))
}

#[test]
fn does_not_overwrite_a_file_that_changed_after_the_page_loaded_it() {
    let s = with_original();
    let revision = get(s.port, "/config").json()["revision"].as_str().unwrap().to_string();
    std::fs::write(s.home.join("config.json"), json!({ "brightness": 7 }).to_string()).unwrap();
    assert_eq!(put(s.port, "/config", &json!({ "brightness": 90 }), &[("If-Match", &revision)]).status, 409);
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(s.home.join("config.json")).unwrap()).unwrap();
    assert_eq!(stored["brightness"], 7);
}

#[test]
fn does_not_overwrite_a_file_that_has_an_error_in_it() {
    let s = with_original();
    std::fs::write(s.home.join("config.json"), r#"{ "brightness": 7, }"#).unwrap();
    assert_eq!(put(s.port, "/config", &json!({ "brightness": 90 }), &[]).status, 409);
    assert_eq!(std::fs::read_to_string(s.home.join("config.json")).unwrap(), r#"{ "brightness": 7, }"#);
}

#[test]
fn keeps_the_previous_file_and_hands_back_the_new_revision() {
    let s = with_original();
    let first = put(s.port, "/config", &json!({ "brightness": 90 }), &[("If-Match", get(s.port, "/config").json()["revision"].as_str().unwrap())]);
    assert_eq!(first.status, 200);
    let backup: Value = serde_json::from_str(&std::fs::read_to_string(s.home.join("config.json.bak")).unwrap()).unwrap();
    assert_eq!(backup, original());
    let revision = first.json()["revision"].as_str().unwrap().to_string();
    assert_eq!(put(s.port, "/config", &json!({ "brightness": 80 }), &[("If-Match", &revision)]).status, 200);
}

#[test]
fn previews_unsaved_settings_without_writing_them() {
    let s = with_original();
    let draft = json!({ "id": "novo", "name": "Novo", "color": "#00ff00", "color2": null, "style": "blink", "times": 1, "periodMs": 60000, "zone": "all" });
    let preview = |config: Value| post(s.port, "/test", &json!({ "effect": "novo", "config": config }));
    assert_eq!(preview(json!({ "brightness": 100, "effects": [draft], "rules": [] })).status, 204);
    until(|| s.lights.count() > 0);
    assert!(s.lights.packets()[0].starts_with("CARG1:500:00ff00ff"), "{}", s.lights.packets()[0]);
    assert_eq!(std::fs::read_to_string(s.home.join("config.json")).unwrap(), original().to_string());
    assert_eq!(preview(json!({ "brightness": 900 })).status, 400);
}

#[test]
fn a_receiver_helper_is_dropped_cleanly() {
    let port = free_port();
    let lights = Receiver::new();
    let service = Service::start(Options { home: temp_dir(), http_port: port, udp_port: lights.port, on_shutdown: None, on_update_changed: None }).unwrap();
    service.close();
    assert!(request(port, "GET", "/health", None, &[]).is_err(), "the port is released");
}

// ---------- updates ----------

/// A test build has no `APP_VERSION`, so it cannot check; one built with it can.
fn can_check() -> bool {
    cfg!(windows) && argb_status::update::release::current().is_some()
}

fn update_file(s: &Running) -> std::path::PathBuf {
    s.home.join("update-options.json")
}

#[test]
fn update_options_start_on_and_a_test_build_cannot_check() {
    let s = start();
    let reply = get(s.port, "/update");
    assert_eq!(reply.status, 200);
    let body = reply.json();
    assert_eq!((body["checkUpdates"].clone(), body["autoUpdate"].clone(), body["canCheck"].clone()), (json!(true), json!(true), json!(can_check())));
    assert!(body["version"].is_string());
    assert_eq!(get(s.port, "/health").json()["canUpdate"], can_check());
}

#[test]
fn saved_update_options_are_read_back_and_stored_in_their_own_file() {
    let s = start();
    let reply = put(s.port, "/update", &json!({ "checkUpdates": true, "autoUpdate": false }), &[]);
    assert_eq!(reply.status, 200);
    let body = get(s.port, "/update").json();
    assert_eq!((body["checkUpdates"].clone(), body["autoUpdate"].clone()), (json!(true), json!(false)));
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(update_file(&s)).unwrap()).unwrap();
    assert_eq!(stored, json!({ "checkUpdates": true, "autoUpdate": false }));
}

#[test]
fn bad_update_options_are_refused_and_nothing_is_written() {
    let s = start();
    assert_eq!(put(s.port, "/update", &json!({ "checkUpdates": true, "autoUpdate": true }), &[]).status, 200);
    let before = std::fs::read_to_string(update_file(&s)).unwrap();
    for body in [json!({ "checkUpdates": "sim", "autoUpdate": true }), json!([]), json!({ "checkUpdates": false }), json!({ "checkUpdates": 1, "autoUpdate": 0 }), json!(null)] {
        let reply = put(s.port, "/update", &body, &[]);
        assert_eq!(reply.status, 400, "{body}");
    }
    assert_eq!(std::fs::read_to_string(update_file(&s)).unwrap(), before, "the file is intact");

    // With nothing saved yet, nothing appears either.
    let fresh = start();
    assert_eq!(put(fresh.port, "/update", &json!({ "checkUpdates": "sim" }), &[]).status, 400);
    assert_eq!(put(fresh.port, "/update", &json!([]), &[]).status, 400);
    assert!(!update_file(&fresh).exists());
}

#[test]
fn saving_the_update_options_tells_the_tray_and_a_refused_save_does_not() {
    let changes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = changes.clone();
    let port = free_port();
    let lights = Receiver::new();
    let service = Service::start(Options {
        home: temp_dir(),
        http_port: port,
        udp_port: lights.port,
        on_shutdown: None,
        on_update_changed: Some(Box::new(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        })),
    })
    .unwrap();
    assert_eq!(put(port, "/update", &json!({ "checkUpdates": "sim" }), &[]).status, 400);
    assert_eq!(changes.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(put(port, "/update", &json!({ "checkUpdates": false, "autoUpdate": false }), &[]).status, 200);
    assert_eq!(changes.load(std::sync::atomic::Ordering::SeqCst), 1);
    service.close();
}

#[test]
fn a_manual_check_is_refused_in_a_build_without_a_version() {
    let s = start();
    if can_check() {
        return; // A real version would start `--update --now`: not something a test should do.
    }
    assert_eq!(post(s.port, "/update/check", &json!({})).status, 409);
}

#[test]
fn the_update_routes_keep_the_host_origin_and_content_type_checks() {
    let s = start();
    let body = br#"{"checkUpdates":true,"autoUpdate":true}"#;
    let rebinding = request(s.port, "GET", "/update", None, &[("Host", "evil.example")]).unwrap();
    let cross_site_put = request(s.port, "PUT", "/update", Some(body), &[("Origin", "https://evil.example")]).unwrap();
    let cross_site_check = request(s.port, "POST", "/update/check", Some(b"{}"), &[("Origin", "https://evil.example")]).unwrap();
    let form = request(s.port, "PUT", "/update", Some(body), &[("Content-Type", "text/plain")]).unwrap();
    assert_eq!([rebinding.status, cross_site_put.status, cross_site_check.status, form.status], [403, 403, 403, 415]);
    assert!(!update_file(&s).exists(), "nothing was saved");
}
