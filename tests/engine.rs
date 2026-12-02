mod common;

use argb_status::config::defaults;
use common::{effect, length, rule, Setup};
use serde_json::{json, Value};

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_permission_request_asks_for_attention() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    assert_eq!(t.shown(), strs(&["s1:attention"]));
}

#[test]
fn a_question_and_a_plan_approval_ask_for_attention() {
    for tool in ["AskUserQuestion", "ExitPlanMode"] {
        let mut t = Setup::new();
        t.send("PreToolUse", json!({ "tool": tool }));
        assert_eq!(t.shown(), strs(&["s1:attention"]), "{tool}");
    }
}

#[test]
fn other_tools_starting_light_nothing_by_default() {
    let mut t = Setup::new();
    t.send("PreToolUse", json!({ "tool": "Read" }));
    assert!(t.shown().is_empty());
}

#[test]
fn the_attention_stops_by_itself_even_without_an_answer() {
    let mut t = Setup::new();
    let at = t.send("PermissionRequest", json!({ "tool": "Bash" }));
    assert_eq!(t.shown_at(at + length("attention")), strs(&["s1:attention"]));
    assert!(t.shown_at(at + length("attention") + 1).is_empty());
}

#[test]
fn answering_ends_the_attention_at_once() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    t.send("PostToolUse", json!({ "tool": "Bash" }));
    assert!(t.shown().is_empty());
}

#[test]
fn another_tool_finishing_in_parallel_keeps_the_attention() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    t.send("PostToolUse", json!({ "tool": "Read" }));
    assert_eq!(t.shown(), strs(&["s1:attention"]));
}

#[test]
fn the_end_of_the_tool_batch_ends_every_wait_of_that_agent_only() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    t.send("PostToolBatch", json!({ "agent": "sub1" }));
    assert_eq!(t.shown(), strs(&["s1:attention"]));
    t.send("PostToolBatch", json!({}));
    assert!(t.shown().is_empty());
}

#[test]
fn a_permission_notification_is_cleared_by_any_finished_tool_of_that_agent() {
    let mut t = Setup::new();
    t.send("Notification", json!({ "sub": "permission_prompt" }));
    assert_eq!(t.shown(), strs(&["s1:attention"]));
    t.send("PostToolUse", json!({ "tool": "Bash" }));
    assert!(t.shown().is_empty());
}

#[test]
fn the_late_permission_notification_does_not_start_the_attention_over() {
    let mut t = Setup::new();
    let at = t.send("PermissionRequest", json!({ "tool": "Bash" }));
    let late = common::raw("Notification", at + 6000, json!({ "sub": "permission_prompt" }));
    t.engine.handle(&t.config, &late, at + 6000);
    assert!(t.shown_at(at + length("attention") + 1).is_empty());
}

#[test]
fn the_idle_notification_is_off_by_default() {
    let mut t = Setup::new();
    t.send("Notification", json!({ "sub": "idle_prompt" }));
    assert!(t.shown().is_empty());
}

#[test]
fn an_elicitation_ends_with_its_result() {
    let mut t = Setup::new();
    t.send("Elicitation", json!({ "tool": "notion" }));
    assert_eq!(t.shown(), strs(&["s1:attention"]));
    t.send("ElicitationResult", json!({ "tool": "notion" }));
    assert!(t.shown().is_empty());
}

#[test]
fn stop_pulses_green_and_gives_the_effect_back() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    let at = t.send("Stop", json!({}));
    assert_eq!(t.shown_at(at), strs(&["s1:done"]));
    assert!(t.shown_at(at + length("done") + 1).is_empty());
}

#[test]
fn stop_with_background_work_has_its_own_effect() {
    let mut t = Setup::new();
    t.send("Stop", json!({ "sub": "background" }));
    assert_eq!(t.shown(), strs(&["s1:background"]));
}

#[test]
fn api_failures_and_the_usage_limit_have_their_own_effects_both_temporary() {
    for (sub, id) in [("server_error", "error"), ("rate_limit", "limit")] {
        let mut t = Setup::new();
        let at = t.send("StopFailure", json!({ "sub": sub }));
        assert_eq!(t.shown_at(at), strs(&[&format!("s1:{id}")]));
        assert!(t.shown_at(at + length(id) + 1).is_empty());
    }
}

#[test]
fn a_new_message_clears_the_outcome() {
    let mut t = Setup::new();
    t.send("StopFailure", json!({}));
    t.send("UserPromptSubmit", json!({}));
    // the failure is gone; what shows is the light that runs while Claude works
    assert_eq!(t.shown(), strs(&["s1:working"]));
}

#[test]
fn the_working_light_runs_from_a_message_to_the_end_of_the_turn() {
    let mut t = Setup::new();
    let at = t.send("UserPromptSubmit", json!({}));
    assert_eq!(t.shown_at(at + 30 * 60_000), strs(&["s1:working"]));
    assert!(t.shown_at(at + 61 * 60_000).is_empty(), "at most an hour");
    let mut t = Setup::new();
    t.send("UserPromptSubmit", json!({}));
    t.send("Stop", json!({}));
    assert_eq!(t.shown(), strs(&["s1:done"]), "the turn ended: the green pulses replace the running light");
}

#[test]
fn everything_else_shows_over_the_working_light() {
    let mut t = Setup::new();
    t.send("UserPromptSubmit", json!({}));
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    t.send("TaskCompleted", json!({}));
    assert_eq!(t.shown(), strs(&["s1:attention", "s1:step", "s1:working"]));
}

#[test]
fn subagents_tasks_and_steps_pulse_below_the_attention() {
    let cases = [
        ("SubagentStop", json!({ "agent": "x" })),
        ("TaskCompleted", json!({})),
        ("PostToolUse", json!({ "sub": "step", "tool": "mcp__ccd_turn__update_plan" })),
    ];
    for (event, extra) in cases {
        let mut t = Setup::new();
        t.send("PermissionRequest", json!({ "tool": "Bash" }));
        t.send(event, extra);
        assert_eq!(t.shown(), strs(&["s1:attention", "s1:step"]), "{event}");
    }
}

#[test]
fn the_order_of_the_effects_is_the_priority() {
    let mut reversed: Vec<Value> = defaults()["effects"].as_array().unwrap().clone();
    reversed.reverse();
    let mut t = Setup::with(json!({ "effects": reversed }));
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    t.send("TaskCompleted", json!({}));
    assert_eq!(t.shown(), strs(&["s1:step", "s1:attention"]));
}

#[test]
fn a_rule_can_pick_the_tools() {
    let mut t = Setup::with(json!({ "effects": [effect("a")], "rules": [rule("r", "PostToolUse", "a", json!({ "tools": ["Bash", "mcp__notion__*"] }))] }));
    for (tool, lights) in [("Read", false), ("Bash", true), ("mcp__notion__search", true), ("mcp__gmail__send", false)] {
        let session = format!("s-{tool}");
        let at = t.send("PostToolUse", json!({ "session": session, "tool": tool }));
        assert_eq!(t.shown_at(at).contains(&format!("{session}:a")), lights, "{tool}");
    }
}

#[test]
fn the_most_specific_rule_wins_whatever_the_order() {
    let mut t = Setup::with(json!({
        "effects": [effect("any"), effect("prefix"), effect("exact")],
        "rules": [
            rule("1", "PostToolUse", "any", json!({})),
            rule("2", "PostToolUse", "prefix", json!({ "tools": ["Ba*"] })),
            rule("3", "PostToolUse", "exact", json!({ "tools": ["Bash"] })),
        ],
    }));
    t.send("PostToolUse", json!({ "session": "a", "tool": "Bash" }));
    t.send("PostToolUse", json!({ "session": "b", "tool": "Bat" }));
    t.send("PostToolUse", json!({ "session": "c", "tool": "Read" }));
    let mut shown = t.shown();
    shown.sort();
    assert_eq!(shown, strs(&["a:exact", "b:prefix", "c:any"]));
}

#[test]
fn a_rule_can_pick_the_kind_and_no_kind_means_normal() {
    let mut t = Setup::with(json!({ "effects": [effect("a")], "rules": [rule("r", "Stop", "a", json!({ "kinds": ["normal"] }))] }));
    t.send("Stop", json!({ "session": "bg", "sub": "background" }));
    t.send("Stop", json!({ "session": "ok" }));
    assert_eq!(t.shown(), strs(&["ok:a"]));
}

#[test]
fn a_rule_on_a_tool_starting_is_not_cut_short_by_a_quick_tool() {
    let mut t = Setup::with(json!({ "effects": [effect("a")], "rules": [rule("r", "PreToolUse", "a", json!({ "tools": ["Bash"] }))] }));
    t.send("PreToolUse", json!({ "tool": "Bash", "call": "c1" }));
    t.send("PostToolUse", json!({ "tool": "Bash", "call": "c1" }));
    assert_eq!(t.shown(), strs(&["s1:a"]));
}

#[test]
fn repeating_on_a_tool_lasts_while_the_tool_runs() {
    let mut t = Setup::with(json!({ "effects": [effect("a")], "rules": [rule("r", "PreToolUse", "a", json!({ "repeatSec": 60 }))] }));
    let at = t.send("PreToolUse", json!({ "tool": "Bash", "call": "c1" }));
    assert_eq!(t.shown_at(at + 30_000), strs(&["s1:a"]));
    assert!(t.shown_at(at + 60_001).is_empty());
    t.send("PostToolUse", json!({ "tool": "Bash", "call": "c1" }));
    assert!(t.shown().is_empty());
}

#[test]
fn repeating_on_a_message_lasts_while_claude_works() {
    for end in ["Stop", "StopFailure"] {
        let mut t = Setup::with(json!({ "effects": [effect("w")], "rules": [rule("r", "UserPromptSubmit", "w", json!({ "repeatSec": 600 }))] }));
        let at = t.send("UserPromptSubmit", json!({}));
        assert_eq!(t.shown_at(at + 300_000), strs(&["s1:w"]));
        t.send(end, json!({}));
        assert!(t.shown().is_empty(), "{end}");
    }
}

#[test]
fn repeating_on_a_subagent_lasts_while_it_runs() {
    let mut t = Setup::with(json!({ "effects": [effect("w")], "rules": [rule("r", "SubagentStart", "w", json!({ "repeatSec": 600 }))] }));
    t.send("SubagentStart", json!({ "agent": "x" }));
    assert_eq!(t.shown(), strs(&["s1:w"]));
    t.send("SubagentStop", json!({ "agent": "x" }));
    assert!(t.shown().is_empty());
}

#[test]
fn the_same_event_again_does_not_restart_an_effect_still_playing() {
    let mut t = Setup::new();
    let at = t.send("TaskCompleted", json!({}));
    t.send("TaskCompleted", json!({}));
    assert_eq!(t.engine.view(&t.config, t.now).items[0].since, at);
}

#[test]
fn compacting_repeats_while_it_runs_and_then_returns() {
    let mut t = Setup::new();
    let at = t.send("PreCompact", json!({}));
    assert_eq!(t.shown_at(at + 120_000), strs(&["s1:compacting"]));
    t.send("PostCompact", json!({}));
    assert!(t.shown().is_empty());
}

#[test]
fn closing_the_session_removes_its_effects() {
    let mut t = Setup::new();
    t.send("StopFailure", json!({}));
    t.send("SessionEnd", json!({}));
    assert!(t.shown().is_empty());
}

#[test]
fn answering_one_session_leaves_the_others_asking() {
    let mut t = Setup::new();
    t.send("PermissionRequest", json!({ "session": "a", "tool": "Bash" }));
    t.send("PermissionRequest", json!({ "session": "b", "tool": "Bash" }));
    t.send("UserPromptSubmit", json!({ "session": "a" }));
    // a's wait is over and it is working now; b still asks
    assert_eq!(t.shown(), strs(&["b:attention", "a:working"]));
}

#[test]
fn without_a_rule_an_event_lights_nothing_but_still_clears() {
    let rules: Vec<Value> = defaults()["rules"].as_array().unwrap().iter().filter(|r| r["event"] != "PermissionRequest").cloned().collect();
    let mut t = Setup::with(json!({ "rules": rules }));
    t.send("PermissionRequest", json!({ "tool": "Bash" }));
    assert!(t.shown().is_empty());
    t.send("Stop", json!({}));
    assert_eq!(t.shown(), strs(&["s1:done"]));
}

#[test]
fn a_muted_project_stays_dark() {
    let mut t = Setup::with(json!({ "projects": { "C:\\segredo": { "mute": true } } }));
    t.send("PermissionRequest", json!({ "tool": "Bash", "cwd": "c:/Segredo/sub" }));
    t.send("SubagentStop", json!({ "cwd": "c:/Segredo/sub", "agent": "x" }));
    assert!(t.shown().is_empty());
}

#[test]
fn sessions_silent_for_too_long_are_forgotten() {
    let mut t = Setup::new();
    let at = t.send("SessionStart", json!({}));
    assert_eq!(t.engine.sessions(&t.config, at).len(), 1);
    assert_eq!(t.engine.sessions(&t.config, at + 61 * 60_000).len(), 0);
}
