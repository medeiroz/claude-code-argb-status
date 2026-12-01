//! Reduces a hook's input to the little the lights need. Prompts, commands and results are skipped while
//! the JSON is read (never held in memory), and nothing beyond this summary is kept.

use serde::Deserialize;
use serde_json::Value;

use crate::event::Event;

const STEP_TOOLS: [&str; 1] = ["mcp__ccd_turn__update_plan"];
const FINISHED: [&str; 5] = ["completed", "failed", "killed", "cancelled", "done"];
/// The answer changes these tools' input, so they are matched by name only.
const BY_NAME: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

/// The fields of a hook's input that matter; any other one is skipped as it is read.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct HookInput {
    hook_event_name: Option<Value>,
    session_id: Option<Value>,
    agent_id: Option<Value>,
    tool_name: Option<Value>,
    mcp_server_name: Option<Value>,
    new_cwd: Option<Value>,
    cwd: Option<Value>,
    notification_type: Option<Value>,
    error: Option<Value>,
    agent_type: Option<Value>,
    background_tasks: Option<Value>,
    tool_input: Option<Value>,
}

fn text(value: &Option<Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// FNV-1a over the canonical JSON: a short fingerprint, not a secret and not reversible in practice.
fn fingerprint(input: &Value) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.to_string().bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")[..12].to_string()
}

fn call_id(input: &HookInput) -> String {
    match &input.tool_input {
        Some(tool_input) if !BY_NAME.contains(&text(&input.tool_name).as_str()) => fingerprint(tool_input),
        _ => String::new(),
    }
}

fn sub_kind(input: &HookInput) -> String {
    match text(&input.hook_event_name).as_str() {
        // The app's internal agents (suggestions, /btw) arrive with an empty type.
        "SubagentStop" => if matches!(&input.agent_type, Some(Value::String(s)) if s.is_empty()) { "internal" } else { "" }.into(),
        "Notification" => text(&input.notification_type),
        "StopFailure" => match &input.error {
            Some(Value::String(error)) => error.clone(),
            _ => String::new(),
        },
        "Stop" => {
            let running = input.background_tasks.as_ref().and_then(Value::as_array).is_some_and(|tasks| {
                tasks.iter().any(|task| !task.get("status").and_then(Value::as_str).is_some_and(|s| FINISHED.contains(&s)))
            });
            if running { "background" } else { "" }.into()
        }
        "PostToolUse" => {
            let args = input.tool_input.as_ref();
            let advanced = args.and_then(|a| a.get("advance")) == Some(&Value::Bool(true));
            let done = args.and_then(|a| a.get("done")).and_then(Value::as_array).is_some_and(|d| !d.is_empty());
            let step_tool = STEP_TOOLS.contains(&text(&input.tool_name).as_str());
            if step_tool && (advanced || done) { "step" } else { "" }.into()
        }
        _ => String::new(),
    }
}

pub fn summarize(input: &HookInput, ts: i64) -> Event {
    let first = |a: &Option<Value>, b: &Option<Value>| if matches!(a, None | Some(Value::Null)) { text(b) } else { text(a) };
    Event {
        event: text(&input.hook_event_name),
        session: text(&input.session_id),
        agent: text(&input.agent_id),
        tool: first(&input.tool_name, &input.mcp_server_name),
        sub: sub_kind(input),
        call: call_id(input),
        cwd: first(&input.new_cwd, &input.cwd),
        ts: Some(ts as f64),
    }
}

/// Summarises a hook input that is already a JSON value (tests, and the `/event` body of older hooks).
pub fn summarize_json(input: &Value, ts: i64) -> Event {
    summarize(&serde_json::from_value(input.clone()).unwrap_or_default(), ts)
}
