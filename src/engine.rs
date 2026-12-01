//! The effects playing in each Claude Code session. No I/O: it receives events and the clock.
//! Hooks are asynchronous, so an event can arrive out of order; everything compares the event's own time.

use crate::config::Config;
use crate::event::Event;
use crate::frame::{View, ViewItem};
use crate::projects::project_muted;
use crate::rules::find_rule;

const QUESTION_TOOLS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];
/// Notices that repeat a request another hook already announced.
const REMINDERS: [&str; 3] = ["permission_prompt", "elicitation_dialog", "elicitation_url_dialog"];
const WAITING_NOTICES: [&str; 4] = ["permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input"];
const SLOTS: usize = 6;
/// The `permission_prompt` notice arrives about six seconds after the request.
const NOTIFY_DELAY_MS: i64 = 6000;
const ENDED_MEMORY_MS: i64 = 60 * 60_000;

/// Claude is stopped, waiting for the person.
fn is_wait(ev: &Event) -> bool {
    match ev.event.as_str() {
        "PermissionRequest" | "Elicitation" => true,
        "PreToolUse" => QUESTION_TOOLS.contains(&ev.tool.as_str()),
        "Notification" => WAITING_NOTICES.contains(&ev.sub.as_str()),
        _ => false,
    }
}

/// The key says what ends the effect. Keys that start with the agent ("" is the main conversation) end per agent.
fn key_for(ev: &Event, rule_id: &str, ends: bool) -> String {
    if matches!(ev.event.as_str(), "Stop" | "StopFailure") {
        return "outcome".into();
    }
    if ev.event == "PreCompact" {
        return "compact".into();
    }
    if !ends {
        return format!("flash|{rule_id}");
    }
    match ev.event.as_str() {
        "Elicitation" => format!("{}|elicitation|{}", ev.agent, ev.tool),
        "Notification" => format!("{}|notify", ev.agent),
        "UserPromptSubmit" => "work".into(),
        "SubagentStart" => format!("{}|run", ev.agent),
        _ => format!("{}|tool|{}|{}", ev.agent, ev.tool, ev.call),
    }
}

#[derive(Clone, Debug)]
struct Entry {
    effect: String,
    since: i64,
    until: i64,
    /// When the event that started it happened.
    ts: i64,
    wait: bool,
    ends: bool,
}

struct Session {
    id: String,
    slot: Option<usize>,
    cwd: String,
    last_seen: i64,
    prompt_at: i64,
    notify_cleared_at: i64,
    /// In order of arrival, which breaks ties between equal effects.
    live: Vec<(String, Entry)>,
    cleared: Vec<(String, i64)>,
}

impl Session {
    fn new(id: &str) -> Session {
        Session { id: id.into(), slot: None, cwd: String::new(), last_seen: 0, prompt_at: i64::MIN, notify_cleared_at: i64::MIN, live: Vec::new(), cleared: Vec::new() }
    }

    fn get(&self, key: &str) -> Option<&Entry> {
        self.live.iter().find(|(k, _)| k == key).map(|(_, e)| e)
    }

    /// Replaces in place, so an entry keeps its position.
    fn set(&mut self, key: String, entry: Entry) {
        match self.live.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = entry,
            None => self.live.push((key, entry)),
        }
    }

    fn remove(&mut self, key: &str) {
        self.live.retain(|(k, _)| k != key);
    }

    /// Ends what depends on a situation that is over, and notes when so a late start is ignored.
    fn end(&mut self, prefix: &str, ts: i64) {
        match self.cleared.iter_mut().find(|(p, _)| p == prefix) {
            Some(entry) => entry.1 = entry.1.max(ts),
            None => self.cleared.push((prefix.into(), ts)),
        }
        self.live.retain(|(key, entry)| !(entry.ends && key.starts_with(prefix) && entry.ts <= ts));
    }

    /// The permission notice does not say which tool: it only goes when no identified wait is left.
    fn end_orphan_notices(&mut self, ts: i64) {
        if self.live.iter().any(|(key, entry)| entry.wait && !key.ends_with("|notify")) {
            return;
        }
        self.notify_cleared_at = self.notify_cleared_at.max(ts);
        self.live.retain(|(_, entry)| !(entry.wait && entry.ts <= ts));
    }

    fn already_ended(&self, ev: &Event, key: &str, now: i64) -> bool {
        let at = ev.time(now);
        let asked = if ev.event == "Notification" && ev.sub == "permission_prompt" { at - NOTIFY_DELAY_MS } else { at };
        (ev.event == "Notification" && asked < self.notify_cleared_at) || self.cleared.iter().any(|(prefix, when)| key.starts_with(prefix.as_str()) && asked < *when)
    }

    fn drop_outcome(&mut self, ts: i64) {
        if self.get("outcome").is_some_and(|e| e.ts <= ts) {
            self.remove("outcome");
        }
    }

    fn apply_ending(&mut self, ev: &Event, ts: i64) {
        let tool_key = format!("{}|tool|{}|{}", ev.agent, ev.tool, ev.call);
        match ev.event.as_str() {
            "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
                self.end(&tool_key, ts);
                self.end_orphan_notices(ts);
            }
            "PostToolBatch" | "SubagentStop" => {
                self.end(&format!("{}|", ev.agent), ts);
                self.end_orphan_notices(ts);
            }
            "ElicitationResult" => {
                self.end(&format!("{}|elicitation|{}", ev.agent, ev.tool), ts);
                self.end_orphan_notices(ts);
            }
            "UserPromptSubmit" => {
                // Background sub-agents keep waiting: only the main conversation is cleared.
                self.prompt_at = self.prompt_at.max(ts);
                for prefix in ["|", "work", "compact"] {
                    self.end(prefix, ts);
                }
                self.drop_outcome(ts);
            }
            "Stop" => {
                // With work in the background, the sub-agents carry on as they were.
                let prefixes: &[&str] = if ev.sub == "background" { &["|", "work", "compact"] } else { &[""] };
                for prefix in prefixes {
                    self.end(prefix, ts);
                }
            }
            "StopFailure" => {
                for prefix in ["|", "work", "compact"] {
                    self.end(prefix, ts);
                }
            }
            // /compact is not a message: the earlier result leaves so the compaction shows.
            "PreCompact" if ev.agent.is_empty() => self.drop_outcome(ts),
            "SessionStart" | "PostCompact" => self.end("compact", ts),
            _ => {}
        }
    }

    fn playing(&self, now: i64) -> impl Iterator<Item = &Entry> {
        self.live.iter().map(|(_, e)| e).filter(move |e| now <= e.until)
    }

    fn apply_rule(&mut self, config: &Config, ev: &Event, now: i64) {
        let Some(rule) = find_rule(&config.rules, ev) else { return };
        let Some(effect) = config.effects.iter().find(|e| e.id == rule.effect) else { return };
        if project_muted(config, &ev.cwd) {
            return;
        }
        let repeat = rule.repeat_sec > 0.0;
        let wait = is_wait(ev);
        // Only waits, the compaction and what repeats are cut short when the situation ends.
        let ends = wait || repeat || ev.event == "PreCompact";
        let key = key_for(ev, &rule.id, ends);
        if ends && self.already_ended(ev, &key, now) {
            return;
        }
        // A reminder of a request already open does not start it over.
        if ev.event == "Notification" && REMINDERS.contains(&ev.sub.as_str()) && self.live.iter().any(|(k, e)| e.wait && !k.ends_with("|notify")) {
            return;
        }
        let outcome = matches!(ev.event.as_str(), "Stop" | "StopFailure");
        if !outcome && self.get(&key).is_some_and(|p| p.effect == effect.id && now < p.until) {
            return;
        }
        let duration = if repeat { rule.repeat_sec * 1000.0 } else { effect.times * effect.period_ms };
        self.set(key, Entry { effect: effect.id.clone(), since: now, until: now + duration.round() as i64, ts: ev.time(now), wait, ends });
    }
}

/// A session as the page lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionInfo {
    pub session: String,
    pub project: String,
    pub slot: Option<usize>,
    pub effect: Option<String>,
    pub last_seen: i64,
}

#[derive(Default)]
pub struct Engine {
    sessions: Vec<Session>,
    ended: Vec<(String, i64)>,
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    pub fn handle(&mut self, config: &Config, ev: &Event, now: i64) {
        if ev.session.is_empty() {
            return;
        }
        let ts = ev.time(now);
        if let Some(at) = self.ended.iter().find(|(id, _)| *id == ev.session).map(|(_, at)| *at) {
            if ts <= at {
                return;
            }
            self.ended.retain(|(id, _)| *id != ev.session);
        }
        if ev.event == "SessionEnd" {
            self.sessions.retain(|s| s.id != ev.session);
            self.ended.push((ev.session.clone(), ts));
            return;
        }
        let index = match self.sessions.iter().position(|s| s.id == ev.session) {
            Some(index) => index,
            None => {
                self.sessions.push(Session::new(&ev.session));
                self.sessions.len() - 1
            }
        };
        let session = &mut self.sessions[index];
        session.last_seen = now;
        if !ev.cwd.is_empty() {
            session.cwd = ev.cwd.clone();
        }
        // An end of turn that comes late, before the current message, is worth nothing.
        if matches!(ev.event.as_str(), "Stop" | "StopFailure") && ts < session.prompt_at {
            return;
        }
        session.apply_ending(ev, ts);
        session.apply_rule(config, ev, now);
    }

    fn forget_silent(&mut self, config: &Config, now: i64) {
        let limit = (config.sessions.expire_minutes * 60_000.0) as i64;
        for session in &mut self.sessions {
            session.live.retain(|(_, e)| e.wait || now <= e.until);
        }
        self.sessions.retain(|s| now - s.last_seen <= limit || s.playing(now).next().is_some());
        self.ended.retain(|(_, at)| now - at <= ENDED_MEMORY_MS);
    }

    /// Only sessions with something to show take a ring point; who had one keeps it.
    fn assign_slots(&mut self, active: &[(usize, i64)]) {
        for (index, session) in self.sessions.iter_mut().enumerate() {
            if !active.iter().any(|(i, _)| *i == index) {
                session.slot = None;
            }
        }
        let mut used: Vec<usize> = active.iter().filter_map(|(i, _)| self.sessions[*i].slot).collect();
        let mut extra = 0;
        let mut order = active.to_vec();
        order.sort_by_key(|(_, since)| *since);
        for (index, _) in order {
            if self.sessions[index].slot.is_some() {
                continue;
            }
            let mut slot = 0;
            while used.contains(&slot) {
                slot += 1;
            }
            self.sessions[index].slot = Some(if slot < SLOTS {
                slot
            } else {
                extra += 1;
                (extra - 1) % SLOTS
            });
            used.push(slot);
        }
    }

    /// Most important first: the effect's place in the list, then the most recent.
    fn ranked(config: &Config, mut items: Vec<(usize, String, i64)>) -> Vec<(usize, String, i64)> {
        let rank = |effect: &str| config.effects.iter().position(|e| e.id == effect);
        items.retain(|(_, effect, _)| rank(effect).is_some());
        items.sort_by(|a, b| rank(&a.1).cmp(&rank(&b.1)).then(b.2.cmp(&a.2)));
        items
    }

    /// Everything playing now, most important first.
    pub fn view(&mut self, config: &Config, now: i64) -> View {
        self.forget_silent(config, now);
        let mut items = Vec::new();
        let mut active: Vec<(usize, i64)> = Vec::new();
        for (index, session) in self.sessions.iter().enumerate() {
            for entry in session.playing(now) {
                items.push((index, entry.effect.clone(), entry.since));
                match active.iter_mut().find(|(i, _)| *i == index) {
                    Some(slot) => slot.1 = slot.1.min(entry.since),
                    None => active.push((index, entry.since)),
                }
            }
        }
        self.assign_slots(&active);
        View {
            items: Self::ranked(config, items)
                .into_iter()
                .map(|(index, effect, since)| {
                    let session = &self.sessions[index];
                    ViewItem { session: session.id.clone(), effect, since, slot: session.slot.unwrap_or(0), project: session.cwd.clone() }
                })
                .collect(),
        }
    }

    pub fn sessions(&mut self, config: &Config, now: i64) -> Vec<SessionInfo> {
        self.forget_silent(config, now);
        self.sessions
            .iter()
            .map(|s| {
                let top = Self::ranked(config, s.playing(now).map(|e| (0, e.effect.clone(), e.since)).collect()).into_iter().next();
                SessionInfo { session: s.id.clone(), project: s.cwd.clone(), slot: s.slot, effect: top.map(|(_, effect, _)| effect), last_seen: s.last_seen }
            })
            .collect()
    }
}
