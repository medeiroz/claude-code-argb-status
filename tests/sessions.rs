//! Hard cases: sub-agents, parallel calls, out-of-order events and several sessions.

mod common;

use argb_status::engine::Engine;
use common::{config_from, raw, Setup};
use serde_json::json;

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn ids(engine: &mut Engine, now: i64) -> Vec<String> {
    let config = config_from(json!({}));
    engine.view(&config, now).items.into_iter().map(|i| i.effect).collect()
}

fn feed(engine: &mut Engine, event: &str, ts: i64, arrived: i64, extra: serde_json::Value) {
    engine.handle(&config_from(json!({})), &raw(event, ts, extra), arrived);
}

#[test]
fn a_finished_turn_keeps_the_wait_of_a_subagent_still_running_in_the_background() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash", "agent": "bg1" }));
    t.send("Stop", json!({ "sub": "background" }));
    assert_eq!(t.shown(), strs(&["s1:attention", "s1:background"]));
}

#[test]
fn a_new_message_keeps_a_subagents_wait() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash", "agent": "bg1" }));
    t.send("UserPromptSubmit", json!({}));
    assert_eq!(t.shown(), strs(&["s1:attention", "s1:working"]));
}

#[test]
fn a_finished_turn_with_nothing_left_running_clears_every_wait() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash", "agent": "sub1" }));
    t.send("Stop", json!({}));
    assert_eq!(t.shown(), strs(&["s1:done"]));
}

#[test]
fn the_apps_internal_agents_do_not_light_up() {
    let mut t = Setup::new();
    t.send("SubagentStop", json!({ "sub": "internal", "agent": "x" }));
    assert!(t.shown().is_empty());
}

#[test]
fn a_parallel_call_of_the_same_tool_does_not_end_another_calls_wait() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "WebFetch", "call": "aaa" }));
    t.wait(6000);
    t.send("Notification", json!({ "sub": "permission_prompt" }));
    t.send("PostToolUse", json!({ "tool": "WebFetch", "call": "bbb" }));
    assert_eq!(t.shown(), strs(&["s1:attention"]));
    t.send("PostToolUse", json!({ "tool": "WebFetch", "call": "aaa" }));
    assert!(t.shown().is_empty());
}

#[test]
fn a_permission_notification_without_an_agent_is_cleared_when_the_subagents_tool_finishes() {
    let mut t = Setup::new();
    t.send("Notification", json!({ "sub": "permission_prompt" }));
    t.send("PostToolUse", json!({ "tool": "Bash", "agent": "sub1", "call": "aaa" }));
    assert!(t.shown().is_empty());
}

#[test]
fn a_permission_notification_arriving_after_its_answer_is_ignored() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash", "call": "aaa" }));
    t.wait(1000);
    t.send("PostToolUse", json!({ "tool": "Bash", "call": "aaa" }));
    t.wait(5000);
    t.send("Notification", json!({ "sub": "permission_prompt" }));
    assert!(t.shown().is_empty());
}

#[test]
fn a_wait_that_arrives_late_after_its_answer_is_ignored() {
    let mut engine = Engine::new();
    feed(&mut engine, "PostToolBatch", 2000, 2000, json!({}));
    feed(&mut engine, "PermissionRequest", 1900, 2010, json!({ "tool": "Bash" }));
    assert!(ids(&mut engine, 2010).is_empty());
}

#[test]
fn a_compaction_that_arrives_after_its_own_end_is_ignored() {
    let mut engine = Engine::new();
    feed(&mut engine, "PostCompact", 2000, 2000, json!({}));
    feed(&mut engine, "PreCompact", 1900, 2010, json!({}));
    assert!(ids(&mut engine, 2010).is_empty());
}

#[test]
fn a_compaction_that_never_finished_ends_with_the_next_message_or_session_start() {
    for next in ["UserPromptSubmit", "SessionStart"] {
        let mut t = Setup::new();
        t.send("PreCompact", json!({}));
        t.send(next, json!({}));
        assert!(!t.shown().contains(&"s1:compacting".to_string()), "{next}");
    }
}

#[test]
fn a_late_stop_from_the_previous_turn_does_not_light_up() {
    let mut engine = Engine::new();
    feed(&mut engine, "UserPromptSubmit", 2000, 2000, json!({}));
    feed(&mut engine, "Stop", 1900, 2010, json!({}));
    // the old turn's end did not light the green; the new message's running light is all there is
    assert_eq!(ids(&mut engine, 2010), strs(&["working"]));
}

#[test]
fn a_late_older_message_does_not_erase_a_newer_failure() {
    let mut engine = Engine::new();
    feed(&mut engine, "StopFailure", 2000, 2000, json!({}));
    feed(&mut engine, "UserPromptSubmit", 1900, 2010, json!({}));
    assert_eq!(ids(&mut engine, 2010), strs(&["error"]));
}

#[test]
fn a_late_event_does_not_revive_a_closed_session() {
    let config = config_from(json!({}));
    let mut engine = Engine::new();
    feed(&mut engine, "SessionEnd", 2000, 2000, json!({}));
    feed(&mut engine, "StopFailure", 1900, 2010, json!({}));
    assert!(engine.sessions(&config, 2010).is_empty());
    feed(&mut engine, "StopFailure", 2500, 2500, json!({}));
    assert_eq!(ids(&mut engine, 2500), strs(&["error"]), "a resumed session counts again");
}

#[test]
fn a_compaction_asked_for_after_a_finish_shows_at_once() {
    let mut t = Setup::new();
    t.send("Stop", json!({}));
    t.send("PreCompact", json!({}));
    assert_eq!(t.shown(), strs(&["s1:compacting"]));
}

#[test]
fn a_subagent_compacting_its_own_context_keeps_the_main_failure() {
    let mut t = Setup::new();
    t.send("StopFailure", json!({}));
    t.send("PreCompact", json!({ "agent": "bg1" }));
    assert_eq!(t.shown(), strs(&["s1:error", "s1:compacting"]));
}

#[test]
fn a_compaction_event_older_than_the_failure_does_not_erase_it() {
    let mut engine = Engine::new();
    feed(&mut engine, "StopFailure", 2000, 2000, json!({}));
    feed(&mut engine, "PreCompact", 1900, 2010, json!({}));
    // The compaction began before the failure, so it is over: only the failure shows.
    assert_eq!(ids(&mut engine, 2010), strs(&["error"]));
}

#[test]
fn between_sessions_with_the_same_effect_the_newest_comes_first() {
    let mut t = Setup::new();
    t.send("StopFailure", json!({ "session": "a" }));
    t.send("StopFailure", json!({ "session": "b" }));
    assert_eq!(t.shown(), strs(&["b:error", "a:error"]));
}

#[test]
fn only_sessions_with_something_to_show_take_a_slot() {
    let mut t = Setup::new();
    for i in 1..=7 {
        t.send("SessionStart", json!({ "session": format!("idle{i}") }));
    }
    t.send("PermissionRequest", json!({ "session": "busy", "tool": "Bash" }));
    assert_eq!(t.engine.view(&t.config, t.now).items[0].slot, 0);
    t.send("StopFailure", json!({ "session": "idle1" }));
    let slots: Vec<usize> = t.engine.view(&t.config, t.now).items.iter().map(|i| i.slot).collect();
    assert_eq!(slots, vec![0, 1]);
}
