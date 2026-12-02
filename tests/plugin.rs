//! The plugin files the program writes for Claude Code and SignalRGB.

mod common;

use std::path::Path;

use argb_status::config::EVENTS;
use argb_status::settings::Settings;
use argb_status::setup::{install_signalrgb_plugin, remove_signalrgb_plugin, render_hooks, render_plugin_json, write_claude_plugin};
use common::temp_dir;
use serde_json::Value;

const HOOKS: &str = include_str!("../plugin/hooks/hooks.json");
const PLUGIN: &str = include_str!("../plugin/.claude-plugin/plugin.json");

fn rendered(exe: &str) -> Value {
    serde_json::from_str(&render_hooks(HOOKS, Path::new(exe))).expect("valid JSON")
}

fn handlers(hooks: &Value, event: &str) -> Vec<Value> {
    hooks["hooks"][event].as_array().unwrap().iter().flat_map(|g| g["hooks"].as_array().unwrap().clone()).collect()
}

#[test]
fn the_hooks_file_carries_the_path_of_the_program_whatever_it_looks_like() {
    for exe in [r"C:\Program Files\Claude Code ARGB Status\argb-status.exe", r#"C:\Users\Zé "o" Silva\x y\argb-status.exe"#] {
        let hooks = rendered(exe);
        for event in ["SessionStart", "UserPromptSubmit"] {
            assert_eq!(handlers(&hooks, event)[0]["command"], exe, "{event}");
            assert_eq!(handlers(&hooks, event)[0]["args"], serde_json::json!(["hook"]));
        }
    }
}

#[test]
fn registers_only_hooks_that_can_never_block_or_replace_claudes_behaviour() {
    let hooks = rendered(r"C:\a\argb-status.exe");
    for banned in ["WorktreeCreate", "WorktreeRemove", "PreSkillShellCommand", "PreModelSwitch", "MessageDisplay"] {
        assert!(hooks["hooks"].get(banned).is_none(), "{banned}");
    }
    // No filter: a rule can be made for any tool.
    assert!(hooks["hooks"]["PreToolUse"][0].get("matcher").is_none());
    for event in EVENTS {
        for handler in handlers(&hooks, event) {
            // "continue" is the default: without this key a failure never blocks anything.
            assert!(handler.get("onFailure").is_none(), "{event}");
        }
    }
}

#[test]
fn only_the_start_of_a_session_and_each_message_open_a_process() {
    let hooks = rendered(r"C:\a\argb-status.exe");
    for event in ["SessionStart", "UserPromptSubmit"] {
        assert_eq!(handlers(&hooks, event)[0]["type"], "command", "{event}");
    }
    // The opening waits for the service to be up, so the events that follow find it.
    assert!(handlers(&hooks, "SessionStart")[0].get("async").is_none());
    assert_eq!(handlers(&hooks, "UserPromptSubmit")[0]["async"], true);
}

#[test]
fn every_other_hook_goes_straight_to_the_service_with_a_short_wait() {
    let hooks = rendered(r"C:\a\argb-status.exe");
    let url = format!("http://127.0.0.1:{}/hook", Settings::from_env().http_port);
    for event in EVENTS.iter().filter(|e| !["SessionStart", "UserPromptSubmit"].contains(e)) {
        let timeout = if *event == "SessionEnd" { 1 } else { 2 };
        assert_eq!(handlers(&hooks, event), vec![serde_json::json!({ "type": "http", "url": url, "timeout": timeout })], "{event}");
    }
}

#[test]
fn the_events_a_rule_can_use_are_exactly_the_registered_hooks() {
    let hooks = rendered(r"C:\a\argb-status.exe");
    let mut registered: Vec<&str> = hooks["hooks"].as_object().unwrap().keys().map(String::as_str).collect();
    let mut known: Vec<&str> = EVENTS.to_vec();
    registered.sort();
    known.sort();
    assert_eq!(registered, known);
}

#[test]
fn the_plugin_takes_the_version_of_the_build() {
    let plugin: Value = serde_json::from_str(&render_plugin_json(PLUGIN, "1.2.3")).unwrap();
    assert_eq!(plugin["version"], "1.2.3");
    assert_eq!(plugin["name"], "argb-status");
}

#[test]
fn writes_the_marketplace_claude_code_installs_from() {
    let dir = temp_dir();
    write_claude_plugin(&dir, Path::new(r"C:\a b\argb-status.exe")).unwrap();
    for file in [".claude-plugin/marketplace.json", "plugin/.claude-plugin/plugin.json", "plugin/hooks/hooks.json", "plugin/skills/config/SKILL.md"] {
        assert!(dir.join(file).is_file(), "{file}");
    }
    let marketplace: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(".claude-plugin/marketplace.json")).unwrap()).unwrap();
    assert_eq!(marketplace["plugins"][0]["source"], "./plugin");
    let hooks: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugin/hooks/hooks.json")).unwrap()).unwrap();
    assert_eq!(hooks["hooks"]["SessionStart"][0]["hooks"][0]["command"], r"C:\a b\argb-status.exe");
}

#[test]
fn installs_the_signalrgb_plugin_and_says_when_nothing_changed() {
    let (plugins, backup) = (temp_dir(), temp_dir().join("backup"));
    assert!(install_signalrgb_plugin(&plugins, &backup, "// v1").unwrap());
    assert_eq!(std::fs::read_to_string(plugins.join("ARGB_Status_Colorful.js")).unwrap(), "// v1");
    assert!(!install_signalrgb_plugin(&plugins, &backup, "// v1").unwrap(), "same content, no restart needed");
    assert!(install_signalrgb_plugin(&plugins, &backup, "// v2").unwrap());
}

#[test]
fn a_plugin_that_differs_only_in_line_endings_does_not_restart_signalrgb() {
    // A build made on Windows carries the file with CRLF, one made elsewhere with LF: same plugin.
    let (plugins, backup) = (temp_dir(), temp_dir().join("backup"));
    std::fs::write(plugins.join("ARGB_Status_Colorful.js"), "// a\r\n// b\r\n").unwrap();
    assert!(!install_signalrgb_plugin(&plugins, &backup, "// a\n// b\n").unwrap());
    assert!(install_signalrgb_plugin(&plugins, &backup, "// a\n// c\n").unwrap(), "a real change still counts");
}

#[test]
fn keeps_a_copy_of_the_community_plugin_it_replaces_and_gives_it_back() {
    let (plugins, backup) = (temp_dir(), temp_dir().join("backup"));
    std::fs::write(plugins.join("Colorful_Motherboard_Controller.js"), "// original").unwrap();
    assert!(install_signalrgb_plugin(&plugins, &backup, "// ours").unwrap());
    assert!(!plugins.join("Colorful_Motherboard_Controller.js").exists(), "two plugins for one device fight over it");
    assert_eq!(std::fs::read_to_string(backup.join("Colorful_Motherboard_Controller.js")).unwrap(), "// original");

    // A second installation never overwrites the copy kept.
    std::fs::write(plugins.join("Colorful_Motherboard_Controller.js"), "// something else").unwrap();
    install_signalrgb_plugin(&plugins, &backup, "// ours").unwrap();
    assert_eq!(std::fs::read_to_string(backup.join("Colorful_Motherboard_Controller.js")).unwrap(), "// original");

    assert!(remove_signalrgb_plugin(&plugins, &backup).unwrap());
    assert!(!plugins.join("ARGB_Status_Colorful.js").exists());
    assert_eq!(std::fs::read_to_string(plugins.join("Colorful_Motherboard_Controller.js")).unwrap(), "// original");
    assert!(!remove_signalrgb_plugin(&plugins, &backup).unwrap(), "nothing left to do");
}
