//! Picks the rule that answers an event: the most specific wins, and on a tie the first.

use crate::config::Rule;
use crate::event::Event;

/// 4 for an exact tool, 2 for a `prefix*`, 0 when the rule has no tool filter; `None` when it excludes the tool.
fn tool_score(patterns: &[String], tool: &str) -> Option<u32> {
    if patterns.is_empty() {
        return Some(0);
    }
    if patterns.iter().any(|p| p == tool) {
        return Some(4);
    }
    patterns.iter().any(|p| p.strip_suffix('*').is_some_and(|prefix| tool.starts_with(prefix))).then_some(2)
}

pub fn find_rule<'a>(rules: &'a [Rule], event: &Event) -> Option<&'a Rule> {
    let kind = if event.sub.is_empty() { "normal" } else { event.sub.as_str() };
    let mut best: Option<(&Rule, u32)> = None;
    for rule in rules {
        if rule.event != event.event || (!rule.kinds.is_empty() && !rule.kinds.iter().any(|k| k == kind)) {
            continue;
        }
        let Some(tool) = tool_score(&rule.tools, &event.tool) else { continue };
        let score = tool + u32::from(!rule.kinds.is_empty());
        if best.is_none_or(|(_, top)| score > top) {
            best = Some((rule, score));
        }
    }
    best.map(|(rule, _)| rule)
}
