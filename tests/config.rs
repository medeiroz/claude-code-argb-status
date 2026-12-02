mod common;

use argb_status::config::{defaults, load_config, merge_config, save_config, validate_config};
use common::temp_dir;
use serde_json::{json, Value};

fn effect(extra: Value) -> Value {
    let mut base = json!({ "id": "x", "name": "X", "color": "#112233", "color2": null, "style": "pulse", "times": 2, "periodMs": 700, "zone": "all" });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    base
}

fn rule(extra: Value) -> Value {
    let mut base = json!({ "id": "r", "event": "Stop", "tools": [], "kinds": [], "effect": "x", "repeatSec": 0 });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    base
}

fn errors_of(user: Value) -> Vec<String> {
    validate_config(&merge_config(&user))
}

#[test]
fn a_partial_setting_keeps_every_other_default() {
    let config = merge_config(&json!({ "sessions": { "mode": "rotate" } }));
    assert_eq!(config["sessions"]["rotateSec"], defaults()["sessions"]["rotateSec"]);
    assert_eq!(config["effects"], defaults()["effects"]);
}

#[test]
fn a_list_from_the_file_replaces_the_default_list_so_items_can_be_removed() {
    let config = merge_config(&json!({ "effects": [effect(json!({}))], "rules": [rule(json!({}))] }));
    assert_eq!(config["effects"].as_array().unwrap().len(), 1);
    assert_eq!(config["rules"][0]["id"], "r");
}

#[test]
fn merging_never_changes_the_defaults() {
    let mut merged = merge_config(&json!({}));
    merged["effects"][0]["color"] = json!("#000000");
    assert_eq!(defaults()["effects"][0]["color"], "#ff1c00");
}

#[test]
fn the_defaults_are_valid() {
    assert_eq!(validate_config(&merge_config(&json!({}))), Vec::<String>::new());
}

#[test]
fn every_default_effect_pulses_a_limited_number_of_times_except_the_running_light() {
    for e in defaults()["effects"].as_array().unwrap() {
        if e["id"] == "working" {
            assert_eq!(e["style"], "chase");
            continue;
        }
        assert_eq!(e["style"], "pulse", "{}", e["id"]);
        assert!(e["times"].as_f64().unwrap() * e["periodMs"].as_f64().unwrap() <= 15_000.0, "{}", e["id"]);
    }
}

#[test]
fn only_the_compaction_and_the_working_light_repeat_by_default_with_a_limit() {
    let repeating: Vec<(String, f64)> = defaults()["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["repeatSec"].as_f64().unwrap() > 0.0)
        .map(|r| (r["event"].as_str().unwrap().to_string(), r["repeatSec"].as_f64().unwrap()))
        .collect();
    // the compaction for at most three minutes, the running light for at most an hour
    assert_eq!(repeating, vec![("PreCompact".to_string(), 180.0), ("UserPromptSubmit".to_string(), 3600.0)]);
}

#[test]
fn the_working_light_is_the_lowest_priority_so_everything_else_shows_over_it() {
    let effects = defaults()["effects"].clone();
    assert_eq!(effects.as_array().unwrap().last().unwrap()["id"], "working");
}

#[test]
fn explains_each_invalid_general_setting() {
    let errors = errors_of(json!({ "brightness": 500, "sessions": { "mode": "sorteio" }, "quietHours": ["25:00", "x"] }));
    for word in ["brightness", "sessions.mode", "quietHours"] {
        assert!(errors.iter().any(|e| e.contains(word)), "{word} em {errors:?}");
    }
}

#[test]
fn explains_each_invalid_effect_field() {
    let bad = [("name", json!("")), ("color", json!("verde")), ("color2", json!("azul")), ("style", json!("gira")),
        ("times", json!(0)), ("periodMs", json!(5)), ("zone", json!("teto")),
        ("background", json!("preto")), ("tail", json!(5)), ("reverse", json!("sim"))];
    for (field, value) in bad {
        let errors = errors_of(json!({ "effects": [effect(json!({ field: value }))], "rules": [] }));
        assert_eq!(errors.len(), 1, "{field}: {errors:?}");
        assert!(errors[0].contains(field), "{field}: {errors:?}");
    }
}

#[test]
fn explains_each_invalid_rule_field() {
    let cases = [
        (json!({ "event": "Nada" }), "event"), (json!({ "effect": "sumiu" }), "sumiu"), (json!({ "tools": "Bash" }), "tools"),
        (json!({ "event": "PostToolUse", "tools": ["a*b"] }), "tools"), (json!({ "tools": ["Bash"] }), "tools"),
        (json!({ "kinds": [1] }), "kinds"), (json!({ "repeatSec": -1 }), "repeatSec"),
        (json!({ "event": "Stop", "repeatSec": 10 }), "repeatSec"),
    ];
    for (extra, expected) in cases {
        let errors = errors_of(json!({ "effects": [effect(json!({}))], "rules": [rule(extra.clone())] }));
        assert_eq!(errors.len(), 1, "{extra}: {errors:?}");
        assert!(errors[0].contains(expected), "{extra}: {errors:?}");
    }
}

#[test]
fn refuses_repeated_ids_and_things_that_are_not_lists() {
    assert!(errors_of(json!({ "effects": [effect(json!({})), effect(json!({}))], "rules": [] }))[0].contains("repetido"));
    assert!(errors_of(json!({ "effects": [effect(json!({}))], "rules": [rule(json!({})), rule(json!({}))] }))[0].contains("repetido"));
    assert!(errors_of(json!({ "effects": {}, "rules": [] })).iter().any(|e| e.contains("effects")));
    assert!(errors_of(json!({ "rules": [null] })).iter().any(|e| e.contains("rules")));
}

#[test]
fn says_so_when_the_file_still_has_the_old_format() {
    assert!(errors_of(json!({ "signals": { "done": { "color": "#000000" } } }))[0].contains("formato antigo"));
}

#[test]
fn a_project_can_only_be_muted() {
    assert_eq!(errors_of(json!({ "projects": { "C:/a": { "mute": true } } })), Vec::<String>::new());
    assert!(errors_of(json!({ "projects": { "C:/a": { "mute": "sim" } } }))[0].contains("projects"));
}

#[test]
fn without_a_file_it_uses_the_defaults() {
    let loaded = load_config(&temp_dir().join("config.json"));
    assert!(loaded.errors.is_empty());
    assert_eq!(loaded.value["rules"], defaults()["rules"]);
}

#[test]
fn a_broken_file_falls_back_to_the_defaults_and_says_why() {
    let file = temp_dir().join("config.json");
    std::fs::write(&file, "{ isto nao e json").unwrap();
    let loaded = load_config(&file);
    assert_eq!(loaded.value["rules"], defaults()["rules"]);
    assert_eq!(loaded.errors.len(), 1);
}

#[test]
fn a_byte_order_mark_is_ignored() {
    let file = temp_dir().join("config.json");
    std::fs::write(&file, "\u{feff}{\"brightness\": 12}").unwrap();
    let loaded = load_config(&file);
    assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
    assert_eq!(loaded.config.brightness, 12.0);
}

#[test]
fn stores_only_what_differs_from_the_defaults_so_new_defaults_still_apply() {
    let file = temp_dir().join("config.json");
    let whole = merge_config(&json!({ "brightness": 20, "sessions": { "mode": "slices" } }));
    assert!(save_config(&file, &whole).is_empty());
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored, json!({ "brightness": 20, "sessions": { "mode": "slices" } }));
}

#[test]
fn numbers_are_compared_by_value() {
    let file = temp_dir().join("config.json");
    save_config(&file, &json!({ "brightness": 35.0 }));
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored, json!({}));
}

#[test]
fn a_changed_list_is_stored_whole() {
    let file = temp_dir().join("config.json");
    let mut whole = merge_config(&json!({}));
    let rules = whole["rules"].as_array().unwrap()[1..].to_vec();
    whole["rules"] = json!(rules);
    assert!(save_config(&file, &whole).is_empty());
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored, json!({ "rules": rules }));
}

#[test]
fn saves_only_a_valid_configuration() {
    let file = temp_dir().join("config.json");
    assert!(save_config(&file, &json!({ "brightness": 20 })).is_empty());
    assert_eq!(save_config(&file, &json!({ "brightness": -1 })).len(), 1);
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored["brightness"], 20);
}
