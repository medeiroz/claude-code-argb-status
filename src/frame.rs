//! Turns what is playing into the 20 colours (RRGGBBAA) of the layer. No I/O.

use crate::config::{Config, Effect};

pub const LEDS: usize = 20;
const CLEAR: &str = "00000000";
const SLICE_LEDS: usize = 6;
const PULSE_FLOOR: f64 = 0.25;

/// One effect playing in one session.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewItem {
    pub session: String,
    pub effect: String,
    pub since: i64,
    pub slot: usize,
    pub project: String,
}

/// Everything playing now, most important first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub items: Vec<ViewItem>,
}

/// Inside the quiet hours; `minutes` is the local time of day.
fn quiet(config: &Config, minutes: u32) -> bool {
    let Some([from, to]) = config.quiet_hours.as_deref().map(|h| [&h[0], &h[1]]) else { return false };
    let minutes_of = |text: &str| text[..2].parse::<u32>().unwrap_or(0) * 60 + text[3..].parse::<u32>().unwrap_or(0);
    let (from, to) = (minutes_of(from), minutes_of(to));
    if from <= to { minutes >= from && minutes < to } else { minutes >= from || minutes < to }
}

/// `#rrggbb` scaled by `scale`, as opaque `rrggbbaa`.
fn shade(color: &str, scale: f64) -> String {
    let channel = |at: usize| (f64::from(u8::from_str_radix(&color[at..at + 2], 16).unwrap_or(0)) * scale).round() as u8;
    format!("{:02x}{:02x}{:02x}ff", channel(1), channel(3), channel(5))
}

/// The colour of an effect at this instant, as opaque `rrggbbaa` (black in the dark phase of a blink).
fn color_at(config: &Config, effect: &Effect, since: i64, now: i64) -> String {
    let elapsed = (now - since).max(0) as f64;
    let period = effect.period_ms;
    let phase = (elapsed % period) / period;
    let odd_turn = (elapsed / period).floor() as i64 % 2 == 1;
    let color = match &effect.color2 {
        Some(second) if odd_turn => second,
        _ => &effect.color,
    };
    let level = if effect.style == "blink" {
        f64::from(u8::from(phase < 0.5))
    } else {
        PULSE_FLOOR + (1.0 - PULSE_FLOOR) * (1.0 - (2.0 * std::f64::consts::PI * phase).cos()) / 2.0
    };
    shade(color, level * (config.brightness / 100.0))
}

/// A colour `amount` of the way from `from` to `to` (both `#rrggbb`), scaled by `scale`, as opaque `rrggbbaa`.
fn blend(from: &str, to: &str, amount: f64, scale: f64) -> String {
    let channel = |text: &str, at: usize| f64::from(u8::from_str_radix(&text[at..at + 2], 16).unwrap_or(0));
    let mixed = |at: usize| ((channel(from, at) + (channel(to, at) - channel(from, at)) * amount) * scale).round() as u8;
    format!("{:02x}{:02x}{:02x}ff", mixed(1), mixed(3), mixed(5))
}

/// How lit the LED at `position` of a ring of `count` is while a light runs round it: full at the head,
/// fading over `tail` percent of the ring behind it, dark ahead of it. One lap takes `period` milliseconds.
fn chase_level(position: usize, count: usize, tail: f64, elapsed: f64, period: f64) -> f64 {
    // Multiplied before dividing, so the head sits exactly on a LED at whole fractions of a lap.
    let head = (elapsed % period) * count as f64 / period;
    let behind = (head - position as f64).rem_euclid(count as f64);
    let length = (count as f64 * tail / 100.0).max(1.0);
    if behind < length { 1.0 - behind / length } else { 0.0 }
}

/// The most important item of each session (items arrive most important first).
fn top_per_session(items: &[&ViewItem]) -> Vec<ViewItem> {
    let mut seen: Vec<&str> = Vec::new();
    items.iter().filter(|item| !seen.contains(&item.session.as_str()) && { seen.push(&item.session); true }).map(|i| (*i).clone()).collect()
}

/// The layer to send, or `None` when there is nothing to say (or the lights are off or quiet).
pub fn render(view: &View, now: i64, local_minutes: u32, config: &Config) -> Option<Vec<String>> {
    if !config.enabled || quiet(config, local_minutes) {
        return None;
    }
    let items: Vec<&ViewItem> = view.items.iter().filter(|i| config.effects.iter().any(|e| e.id == i.effect)).collect();
    if items.is_empty() {
        return None;
    }
    let mut leds = vec![CLEAR.to_string(); LEDS];
    let mut paint = |item: &ViewItem, indexes: Option<Vec<usize>>| {
        let Some(effect) = config.effects.iter().find(|e| e.id == item.effect) else { return };
        let given = indexes.is_some();
        let zone = indexes.unwrap_or_else(|| config.zones.get(&effect.zone).or_else(|| config.zones.get("all")).cloned().unwrap_or_default());
        if effect.style == "chase" {
            // Everything in the zone goes dark, and a light runs round each group of it: the rings, the frames
            // and the rear fan each have their own, in step. (A zone that is not "all" is one group.)
            let background = effect.background.as_deref().unwrap_or("#000000");
            let scale = config.brightness / 100.0;
            for &i in zone.iter().filter(|i| **i < LEDS) {
                leds[i] = blend(background, background, 0.0, scale);
            }
            let named: Vec<Vec<usize>> = config.zones.iter().filter(|(name, _)| name.as_str() != "all").map(|(_, z)| z.clone()).collect();
            let groups = if effect.zone == "all" && !given { named } else { vec![zone] };
            let elapsed = (now - item.since).max(0) as f64;
            for group in groups {
                for (position, &i) in group.iter().enumerate().filter(|(_, i)| **i < LEDS) {
                    // Going the other way round is the same ring read from the other end.
                    let place = if effect.reverse == Some(true) { group.len() - 1 - position } else { position };
                    let level = chase_level(place, group.len(), effect.tail.unwrap_or(50.0), elapsed, effect.period_ms);
                    leds[i] = blend(background, &effect.color, level, scale);
                }
            }
            return;
        }
        let color = color_at(config, effect, item.since, now);
        for i in zone.into_iter().filter(|i| *i < LEDS) {
            leds[i] = color.clone();
        }
    };

    match config.sessions.mode.as_str() {
        "slices" => {
            // Ring point i and the frame LED beside it; the rear fan shows the most important.
            // Painted from least to most important, so with more than 6 sessions the important one stays on top.
            let tops = top_per_session(&items);
            for item in tops.iter().rev() {
                paint(item, Some(vec![item.slot, item.slot + SLICE_LEDS]));
            }
            paint(&tops[0], Some(config.zones.get("rear").cloned().unwrap_or_default()));
        }
        "rotate" => {
            let tops = top_per_session(&items);
            let turn_ms = config.sessions.rotate_sec * 1000.0;
            // What just arrived shows first; then the sessions take turns.
            let mut arrived: Option<&ViewItem> = None;
            for item in &tops {
                if ((now - item.since) as f64) < turn_ms && arrived.is_none_or(|a| item.since > a.since) {
                    arrived = Some(item);
                }
            }
            let turn = ((now as f64 / turn_ms).floor() as i64).rem_euclid(tops.len() as i64) as usize;
            paint(arrived.unwrap_or(&tops[turn]), None);
        }
        _ => {
            // The most important is painted last; the others show where it does not reach.
            for item in items.iter().rev() {
                paint(item, None);
            }
        }
    }
    Some(leds)
}

pub fn encode(leds: &[String], ttl_ms: u32) -> String {
    format!("CARG1:{ttl_ms}:{}", leds.concat())
}
