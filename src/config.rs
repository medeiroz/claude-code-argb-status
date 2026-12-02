//! Configuration: the user's JSON file on top of these defaults. Lists replace the default lists whole (that is
//! what lets an item be deleted); objects are merged. Error messages are the user's language.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Map, Value};

pub const STYLES: [&str; 3] = ["pulse", "blink", "chase"];
pub const SESSION_MODES: [&str; 3] = ["priority", "rotate", "slices"];

/// The hooks registered by the plugin.
pub const EVENTS: &[&str] = &[
    "PreToolUse", "PostToolUse", "PostToolUseFailure", "PostToolBatch", "PermissionRequest", "PermissionDenied",
    "Elicitation", "ElicitationResult", "Notification", "UserPromptSubmit", "UserPromptExpansion", "Stop", "StopFailure",
    "SubagentStart", "SubagentStop", "TaskCreated", "TaskCompleted", "TeammateIdle", "PreCompact", "PostCompact",
    "SessionStart", "SessionEnd", "InstructionsLoaded", "ConfigChange", "CwdChanged", "DirectoryAdded", "PostModelSwitch",
];
/// Events that accept a tool filter.
pub const TOOL_EVENTS: &[&str] = &["PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"];
/// Events with a recognisable end, so an effect can repeat while the situation lasts.
pub const REPEATABLE: &[&str] = &["PreToolUse", "PermissionRequest", "Elicitation", "Notification", "UserPromptSubmit", "SubagentStart", "PreCompact"];

fn effect(id: &str, name: &str, color: &str, times: u32, period_ms: u32, color2: Option<&str>) -> Value {
    json!({ "id": id, "name": name, "color": color, "color2": color2, "style": "pulse", "times": times, "periodMs": period_ms, "zone": "all" })
}

/// A light that runs round the case on a background: `lap_ms` is the time of one lap.
fn chase(id: &str, name: &str, color: &str, background: &str, lap_ms: u32) -> Value {
    json!({
        "id": id, "name": name, "color": color, "color2": null, "style": "chase", "times": 1, "periodMs": lap_ms, "zone": "all",
        "background": background, "tail": 60, "reverse": false,
    })
}

fn rule(id: &str, event: &str, effect: &str, tools: &[&str], kinds: &[&str], repeat_sec: u32) -> Value {
    json!({ "id": id, "event": event, "tools": tools, "kinds": kinds, "effect": effect, "repeatSec": repeat_sec })
}

/// The factory settings. The order of the effects is their priority.
pub fn defaults() -> Value {
    json!({
        "enabled": true,
        "brightness": 35,
        "quietHours": null,
        "sessions": { "mode": "priority", "rotateSec": 4, "expireMinutes": 60 },
        "zones": {
            "all": (0..20).collect::<Vec<u32>>(),
            "rings": [0, 1, 2, 3, 4, 5],
            "frames": [6, 7, 8, 9, 10, 11],
            "rear": [12, 13, 14, 15],
        },
        "effects": [
            effect("attention", "Atenção", "#ff1c00", 8, 1500, None),
            effect("error", "Erro", "#ff0000", 5, 700, None),
            effect("limit", "Limite de uso", "#a000ff", 5, 1500, None),
            effect("background", "Pronto, mas segue", "#00ff00", 4, 700, Some("#0030ff")),
            effect("done", "Pronto", "#00ff00", 3, 700, None),
            effect("step", "Etapa", "#0030ff", 3, 700, None),
            effect("compacting", "Resumindo", "#6000a0", 3, 2400, None),
            // The lowest priority: while Claude works the case goes dark and a cyan light runs round it.
            chase("working", "Trabalhando", "#00c0c0", "#000000", 1800),
        ],
        "rules": [
            rule("question", "PreToolUse", "attention", &["AskUserQuestion", "ExitPlanMode"], &[], 0),
            rule("permission", "PermissionRequest", "attention", &[], &[], 0),
            rule("elicitation", "Elicitation", "attention", &[], &[], 0),
            rule("notice", "Notification", "attention", &[],
                &["permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input"], 0),
            rule("stop", "Stop", "done", &[], &["normal"], 0),
            rule("stop-background", "Stop", "background", &[], &["background"], 0),
            rule("subagent", "SubagentStop", "step", &[], &["normal"], 0),
            rule("task", "TaskCompleted", "step", &[], &[], 0),
            rule("step", "PostToolUse", "step", &[], &["step"], 0),
            rule("agent-done", "Notification", "step", &[], &["agent_completed"], 0),
            rule("error", "StopFailure", "error", &[], &[], 0),
            rule("limit", "StopFailure", "limit", &[], &["rate_limit"], 0),
            rule("compact", "PreCompact", "compacting", &[], &[], 180),
            // From a message of yours until Claude stops, at most an hour.
            rule("working", "UserPromptSubmit", "working", &[], &[], 3600),
        ],
        // "C:/path": { "mute": true }
        "projects": {},
    })
}

/// Objects are summed; anything else from `extra` replaces `base`.
fn merge(base: &Value, extra: Option<&Value>) -> Value {
    match (base, extra) {
        (Value::Object(b), Some(Value::Object(e))) => {
            let mut out = Map::new();
            for key in b.keys().chain(e.keys().filter(|k| !b.contains_key(*k))) {
                out.insert(key.clone(), merge(b.get(key).unwrap_or(&Value::Null), e.get(key)));
            }
            Value::Object(out)
        }
        (_, Some(extra)) => extra.clone(),
        (base, None) => base.clone(),
    }
}

/// The defaults with `user` on top; a `user` that is not an object changes nothing.
pub fn merge_config(user: &Value) -> Value {
    merge(&defaults(), user.is_object().then_some(user))
}

fn show(value: Option<&Value>) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn is_text(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty())
}

fn is_color(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|s| s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

fn within(value: Option<&Value>, min: f64, max: f64) -> bool {
    value.and_then(Value::as_f64).is_some_and(|n| n.is_finite() && n >= min && n <= max)
}

fn is_count(value: Option<&Value>, min: f64, max: f64) -> bool {
    within(value, min, max) && value.and_then(Value::as_f64).is_some_and(|n| n.fract() == 0.0)
}

fn is_hour(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
        && (b[0] < b'2' || (b[0] == b'2' && b[1] <= b'3'))
        && b[3] <= b'5'
}

fn at<'a>(config: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(config, |value, key| value.get(*key))
}

/// Every problem with a merged configuration, in the user's language. Empty means valid.
pub fn validate_config(config: &Value) -> Vec<String> {
    if config.get("signals").is_some() || config.get("events").is_some() {
        return vec![r#""signals" e "events" sao do formato antigo; use "effects" e "rules""#.into()];
    }
    let mut errors = Vec::new();
    let mut need = |ok: bool, message: String| {
        if !ok {
            errors.push(message);
        }
    };

    need(config.get("enabled").is_some_and(Value::is_boolean), "enabled deve ser true ou false".into());
    need(within(config.get("brightness"), 0.0, 100.0), "brightness deve ficar entre 0 e 100".into());
    match config.get("quietHours") {
        Some(Value::Null) => {}
        other => need(
            other.and_then(Value::as_array).is_some_and(|a| a.len() == 2 && a.iter().all(|h| h.as_str().is_some_and(is_hour))),
            r#"quietHours deve ser null ou ["HH:MM", "HH:MM"]"#.into(),
        ),
    }
    need(
        at(config, &["sessions", "mode"]).and_then(Value::as_str).is_some_and(|m| SESSION_MODES.contains(&m)),
        format!("sessions.mode deve ser {}", SESSION_MODES.join(", ")),
    );
    need(within(at(config, &["sessions", "rotateSec"]), 1.0, 600.0), "sessions.rotateSec deve ficar entre 1 e 600".into());
    need(within(at(config, &["sessions", "expireMinutes"]), 1.0, 1440.0), "sessions.expireMinutes deve ficar entre 1 e 1440".into());
    let zones = config.get("zones").and_then(Value::as_object);
    for (name, leds) in zones.into_iter().flatten() {
        let ok = leds.as_array().is_some_and(|a| a.iter().all(|i| i.as_i64().is_some_and(|n| (0..20).contains(&n))));
        need(ok, format!("zones.{name}: LEDs de 0 a 19"));
    }

    // A list of items with unique ids; returns the ids.
    let list = |name: &str, items: Option<&Value>, check: &mut dyn FnMut(&Value, &str, &mut Vec<String>)| {
        let mut ids: Vec<String> = Vec::new();
        let mut problems = Vec::new();
        match items.and_then(Value::as_array) {
            None => problems.push(format!("{name} deve ser uma lista")),
            Some(items) => {
                for (index, item) in items.iter().enumerate() {
                    let id = item.get("id");
                    if !item.is_object() || !is_text(id) {
                        problems.push(format!("{name}[{index}] precisa ser um objeto com id"));
                        continue;
                    }
                    let id = id.and_then(Value::as_str).unwrap_or_default().to_string();
                    if ids.contains(&id) {
                        problems.push(format!(r#"{name}: id "{id}" repetido"#));
                    }
                    check(item, &format!("{name}.{id}"), &mut problems);
                    ids.push(id);
                }
            }
        }
        (ids, problems)
    };

    let (effect_ids, problems) = list("effects", config.get("effects"), &mut |e, at, p| {
        let mut need = |ok: bool, message: String| {
            if !ok {
                p.push(message);
            }
        };
        need(is_text(e.get("name")), format!("{at}.name nao pode ficar vazio"));
        need(is_color(e.get("color")), format!("{at}.color deve ser #rrggbb"));
        need(matches!(e.get("color2"), None | Some(Value::Null)) || is_color(e.get("color2")), format!("{at}.color2 deve ser #rrggbb ou null"));
        need(e.get("style").and_then(Value::as_str).is_some_and(|s| STYLES.contains(&s)), format!("{at}.style deve ser {}", STYLES.join(", ")));
        need(is_count(e.get("times"), 1.0, 100.0), format!("{at}.times deve ser um inteiro entre 1 e 100"));
        need(within(e.get("periodMs"), 100.0, 60000.0), format!("{at}.periodMs deve ficar entre 100 e 60000"));
        let zone = e.get("zone").and_then(Value::as_str);
        need(zone.is_some_and(|z| zones.is_some_and(|zs| zs.contains_key(z))), format!("{at}.zone desconhecida"));
        // Only the running light uses these three; each may be left out or null.
        let unset = |key: &str| matches!(e.get(key), None | Some(Value::Null));
        need(unset("background") || is_color(e.get("background")), format!("{at}.background deve ser #rrggbb ou null"));
        need(unset("tail") || within(e.get("tail"), 10.0, 100.0), format!("{at}.tail deve ficar entre 10 e 100"));
        need(unset("reverse") || e.get("reverse").is_some_and(Value::is_boolean), format!("{at}.reverse deve ser true ou false"));
    });
    errors.extend(problems);

    let (_, problems) = list("rules", config.get("rules"), &mut |r, at, p| {
        let mut need = |ok: bool, message: String| {
            if !ok {
                p.push(message);
            }
        };
        let event = r.get("event").and_then(Value::as_str);
        need(event.is_some_and(|e| EVENTS.contains(&e)), format!(r#"{at}.event desconhecido: "{}""#, show(r.get("event"))));
        let effect = r.get("effect").and_then(Value::as_str);
        need(effect.is_some_and(|e| effect_ids.iter().any(|id| id == e)), format!(r#"{at}.effect: efeito "{}" nao existe"#, show(r.get("effect"))));
        let tools = r.get("tools").and_then(Value::as_array);
        let tools_ok = tools.is_some_and(|a| {
            // A `*` is only a prefix wildcard: it can only come last.
            a.iter().all(|t| is_text(Some(t)) && !t.as_str().is_some_and(|s| s.chars().rev().skip(1).any(|c| c == '*')))
        });
        need(tools_ok, format!("{at}.tools deve ser uma lista de nomes (* so no fim)"));
        need(
            !tools_ok || tools.is_some_and(Vec::is_empty) || event.is_some_and(|e| TOOL_EVENTS.contains(&e)),
            format!("{at}.tools: {} nao tem ferramenta", show(r.get("event"))),
        );
        need(r.get("kinds").and_then(Value::as_array).is_some_and(|a| a.iter().all(|k| is_text(Some(k)))), format!("{at}.kinds deve ser uma lista de textos"));
        need(within(r.get("repeatSec"), 0.0, 3600.0), format!("{at}.repeatSec deve ficar entre 0 e 3600"));
        let repeats = r.get("repeatSec").and_then(Value::as_f64).is_some_and(|n| n > 0.0);
        need(!repeats || event.is_some_and(|e| REPEATABLE.contains(&e)), format!("{at}.repeatSec: {} nao tem fim para repetir ate la", show(r.get("event"))));
    });
    errors.extend(problems);

    for (path, project) in config.get("projects").and_then(Value::as_object).into_iter().flatten() {
        let ok = project.is_object() && matches!(project.get("mute"), None | Some(Value::Bool(_)));
        if !ok {
            errors.push(format!(r#"projects.{path}: use {{"mute": true}}"#));
        }
    }
    errors
}

/// A validated configuration, typed for the engine.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub enabled: bool,
    pub brightness: f64,
    pub quiet_hours: Option<Vec<String>>,
    pub sessions: Sessions,
    pub zones: BTreeMap<String, Vec<usize>>,
    pub effects: Vec<Effect>,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub projects: BTreeMap<String, Project>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sessions {
    pub mode: String,
    pub rotate_sec: f64,
    pub expire_minutes: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub color2: Option<String>,
    pub style: String,
    pub times: f64,
    pub period_ms: f64,
    pub zone: String,
    /// The running light's background; black (everything off) when left out.
    #[serde(default)]
    pub background: Option<String>,
    /// How much of the ring the running light's tail covers, in percent; 50 when left out.
    #[serde(default)]
    pub tail: Option<f64>,
    /// The running light goes the other way round.
    #[serde(default)]
    pub reverse: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub event: String,
    pub tools: Vec<String>,
    pub kinds: Vec<String>,
    pub effect: String,
    pub repeat_sec: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub mute: bool,
}

impl Config {
    /// `value` must have passed `validate_config`.
    pub fn from_value(value: &Value) -> anyhow::Result<Config> {
        Ok(serde_json::from_value(value.clone())?)
    }

    /// The factory settings.
    pub fn factory() -> Config {
        Config::from_value(&merge_config(&Value::Null)).expect("the defaults are valid")
    }
}

/// What a read of the user's file gave: the configuration in force and why a broken file was not used.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub value: Value,
    pub config: Config,
    pub errors: Vec<String>,
}

impl Loaded {
    fn defaults(errors: Vec<String>) -> Loaded {
        let value = merge_config(&Value::Null);
        Loaded { config: Config::from_value(&value).expect("the defaults are valid"), value, errors }
    }
}

/// Reads the file. Without it, or with a broken one, the defaults apply (the second case says why).
pub fn load_config(file: &Path) -> Loaded {
    let Ok(bytes) = std::fs::read(file) else {
        return Loaded::defaults(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match serde_json::from_str::<Value>(text) {
        Err(error) => Loaded::defaults(vec![format!("config.json ilegivel: {error}")]),
        Ok(user) => {
            let value = merge_config(&user);
            let errors = validate_config(&value);
            if !errors.is_empty() {
                return Loaded::defaults(errors);
            }
            match Config::from_value(&value) {
                Ok(config) => Loaded { value, config, errors },
                Err(error) => Loaded::defaults(vec![format!("config.json ilegivel: {error}")]),
            }
        }
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// Only what differs from the defaults, so a new default still reaches who never changed it.
fn difference(value: &Value, base: Option<&Value>) -> Option<Value> {
    match (value, base) {
        (Value::Object(v), Some(Value::Object(b))) => {
            let changed: Map<String, Value> =
                v.iter().filter_map(|(key, item)| difference(item, b.get(key)).map(|d| (key.clone(), d))).collect();
            (!changed.is_empty()).then_some(Value::Object(changed))
        }
        (value, Some(base)) if same(value, base) => None,
        (value, _) => Some(value.clone()),
    }
}

/// Validates `user` on top of the defaults and writes what differs. Returns the errors; nothing is written
/// when there are any.
pub fn save_config(file: &Path, user: &Value) -> Vec<String> {
    let config = merge_config(user);
    let errors = validate_config(&config);
    if !errors.is_empty() {
        return errors;
    }
    let text = difference(&config, Some(&defaults())).unwrap_or_else(|| json!({}));
    let written = (|| -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, format!("{}\n", serde_json::to_string_pretty(&text).unwrap_or_default()))?;
        std::fs::rename(&tmp, file)
    })();
    written.err().map(|e| vec![format!("nao foi possivel gravar o arquivo: {e}")]).unwrap_or_default()
}
