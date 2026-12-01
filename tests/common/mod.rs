//! Helpers shared by the integration tests.
#![allow(dead_code)]

pub mod http;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use argb_status::config::{merge_config, validate_config, Config};
use argb_status::engine::Engine;
use argb_status::event::Event;
use serde_json::{json, Value};

/// A fresh, empty directory under the system temp folder.
pub fn temp_dir() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("argb-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The defaults with `user` on top, which must be valid.
pub fn config_from(user: Value) -> Config {
    let merged = merge_config(&user);
    assert_eq!(validate_config(&merged), Vec::<String>::new());
    Config::from_value(&merged).unwrap()
}

/// How long a default effect plays.
pub fn length(effect: &str) -> i64 {
    let config = config_from(json!({}));
    let e = config.effects.iter().find(|e| e.id == effect).unwrap();
    (e.times * e.period_ms) as i64
}

pub fn effect(id: &str) -> Value {
    json!({ "id": id, "name": id, "color": "#112233", "color2": null, "style": "pulse", "times": 2, "periodMs": 700, "zone": "all" })
}

pub fn rule(id: &str, event: &str, effect: &str, extra: Value) -> Value {
    let mut base = json!({ "id": id, "event": event, "tools": [], "kinds": [], "effect": effect, "repeatSec": 0 });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    base
}

/// A raw event at a given time; `extra` overrides the fields.
pub fn raw(event: &str, ts: i64, extra: Value) -> Event {
    let mut base = json!({ "event": event, "session": "s1", "agent": "", "tool": "", "sub": "", "call": "", "cwd": "", "ts": ts });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).unwrap()
}

/// An engine with its configuration and a clock that moves 10 ms per event.
pub struct Setup {
    pub engine: Engine,
    pub config: Config,
    pub now: i64,
}

impl Setup {
    pub fn new() -> Setup {
        Setup::with(json!({}))
    }

    pub fn with(user: Value) -> Setup {
        Setup { engine: Engine::new(), config: config_from(user), now: 1000 }
    }

    /// Sends an event from session `s1` (unless `extra` says otherwise) and returns the time it happened.
    pub fn send(&mut self, event: &str, extra: Value) -> i64 {
        self.now += 10;
        let mut base = json!({ "cwd": "C:/a" });
        base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let ev = raw(event, self.now, base);
        self.engine.handle(&self.config, &ev, self.now);
        self.now
    }

    pub fn wait(&mut self, ms: i64) {
        self.now += ms;
    }

    /// `session:effect` of everything playing at `at`, most important first.
    pub fn shown_at(&mut self, at: i64) -> Vec<String> {
        self.engine.view(&self.config, at).items.iter().map(|i| format!("{}:{}", i.session, i.effect)).collect()
    }

    pub fn shown(&mut self) -> Vec<String> {
        self.shown_at(self.now)
    }
}
