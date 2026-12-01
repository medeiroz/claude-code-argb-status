//! What the lights need to know about one hook event.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Event {
    /// The hook name, e.g. `PostToolUse`.
    pub event: String,
    pub session: String,
    /// The sub-agent that raised it; empty for the main conversation.
    pub agent: String,
    pub tool: String,
    /// The kind within the event: notification type, API error, `background`, `step`, `internal`.
    pub sub: String,
    /// A fingerprint of the call, to tell parallel calls of one tool apart.
    pub call: String,
    pub cwd: String,
    /// When it happened, in milliseconds since the epoch. A missing one means "now".
    pub ts: Option<f64>,
}

impl Event {
    /// A real hook event: a known hook name from a session. Anything else (a stray JSON array, say, which
    /// would otherwise read as a list of fields) is not worth acting on.
    pub fn is_hook(&self) -> bool {
        crate::config::EVENTS.contains(&self.event.as_str()) && !self.session.is_empty()
    }

    /// The same event with a time that is never in the future; hooks run asynchronously and the clock
    /// they report may be a little off.
    pub fn resolved(mut self, now: i64) -> Event {
        let now = now as f64;
        self.ts = Some(self.ts.filter(|t| t.is_finite()).map_or(now, |t| t.min(now)));
        self
    }

    pub(crate) fn time(&self, now: i64) -> i64 {
        self.ts.map_or(now, |t| t as i64)
    }
}
