use argb_status::event::Event;
use argb_status::summarize::{summarize, summarize_json, HookInput};
use serde_json::{json, Value};

fn base(name: &str) -> Value {
    json!({ "session_id": "s1", "cwd": "C:/proj", "hook_event_name": name })
}

fn with(name: &str, extra: Value) -> Event {
    let mut input = base(name);
    input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    summarize_json(&input, 1)
}

#[test]
fn keeps_only_what_the_lights_need_and_drops_conversation_content() {
    let event = with("UserPromptSubmit", json!({ "prompt": "segredo", "transcript_path": "x", "session_title": "t" }));
    let expected = Event { event: "UserPromptSubmit".into(), session: "s1".into(), cwd: "C:/proj".into(), ts: Some(1.0), ..Event::default() };
    assert_eq!(event, expected);
}

#[test]
fn never_carries_tool_input_or_output() {
    let event = with("PostToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "segredo" }, "tool_response": "segredo" }));
    assert!(!format!("{event:?}").contains("segredo"));
    assert_eq!(event.tool, "Bash");
}

#[test]
fn uses_the_notification_type_as_sub_kind() {
    assert_eq!(with("Notification", json!({ "notification_type": "idle_prompt", "message": "m" })).sub, "idle_prompt");
}

#[test]
fn uses_the_api_error_as_sub_kind_of_stopfailure() {
    assert_eq!(with("StopFailure", json!({ "error": "rate_limit" })).sub, "rate_limit");
}

#[test]
fn marks_a_stop_that_leaves_background_work_running() {
    assert_eq!(with("Stop", json!({ "background_tasks": [{ "id": "a", "status": "running" }] })).sub, "background");
}

#[test]
fn does_not_count_finished_background_tasks() {
    assert_eq!(with("Stop", json!({ "background_tasks": [{ "id": "a", "status": "completed" }] })).sub, "");
}

#[test]
fn recognises_a_finished_step_in_the_desktop_task_list() {
    let plan = |input: Value| with("PostToolUse", json!({ "tool_name": "mcp__ccd_turn__update_plan", "tool_input": input })).sub;
    assert_eq!(plan(json!({ "advance": true })), "step");
    assert_eq!(plan(json!({ "done": [2] })), "step");
    assert_eq!(plan(json!({ "items": [] })), "");
}

#[test]
fn identifies_the_subagent_and_the_elicitation_server() {
    assert_eq!(with("Stop", json!({ "agent_id": "ag1" })).agent, "ag1");
    assert_eq!(with("Elicitation", json!({ "mcp_server_name": "notion" })).tool, "notion");
}

#[test]
fn tells_apart_two_calls_of_the_same_tool_without_carrying_their_content() {
    let call = |command: &str, name: &str| with(name, json!({ "tool_name": "Bash", "tool_input": { "command": command } }));
    assert_ne!(call("segredo-1", "PermissionRequest").call, call("segredo-2", "PermissionRequest").call);
    assert_eq!(call("segredo-1", "PermissionRequest").call, call("segredo-1", "PostToolUse").call);
    let id = call("segredo-1", "PermissionRequest").call;
    assert!(id.len() == 12 && id.bytes().all(|b| b.is_ascii_hexdigit()), "{id}");
    assert!(!format!("{:?}", call("segredo-1", "PermissionRequest")).contains("segredo"));
}

#[test]
fn questions_and_plans_are_matched_by_name_because_the_answer_changes_their_input() {
    for tool in ["AskUserQuestion", "ExitPlanMode"] {
        assert_eq!(with("PostToolUse", json!({ "tool_name": tool, "tool_input": { "answers": 1 } })).call, "");
    }
}

#[test]
fn marks_the_apps_internal_agents() {
    assert_eq!(with("SubagentStop", json!({ "agent_type": "" })).sub, "internal");
    assert_eq!(with("SubagentStop", json!({ "agent_type": "Explore" })).sub, "");
}

#[test]
fn reads_a_huge_input_as_a_stream_without_keeping_what_it_skips() {
    // A result of 40 MB sits between the fields that matter; only those are kept.
    let big = "x".repeat(40 * 1024 * 1024);
    let text = format!(r#"{{"hook_event_name":"PostToolUse","session_id":"s9","tool_name":"Bash","tool_response":"{big}","cwd":"C:/z"}}"#);
    let input: HookInput = serde_json::from_reader(text.as_bytes()).unwrap();
    let event = summarize(&input, 5);
    assert_eq!((event.event.as_str(), event.session.as_str(), event.tool.as_str(), event.cwd.as_str()), ("PostToolUse", "s9", "Bash", "C:/z"));
}
