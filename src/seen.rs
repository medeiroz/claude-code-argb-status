//! Tool names and project folders seen so far, so the page can offer them as choices.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::config::TOOL_EVENTS;
use crate::event::Event;

const MAX_TOOLS: usize = 300;
const MAX_PROJECTS: usize = 60;
const MAX_LENGTH: usize = 300;

pub struct Seen {
    file: PathBuf,
    tools: Vec<String>,
    projects: Vec<String>,
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Adds `value`, forgetting the oldest beyond `max`; false when there was nothing to add.
fn add(list: &mut Vec<String>, value: &str, max: usize) -> bool {
    if value.is_empty() || value.len() > MAX_LENGTH || list.iter().any(|v| v == value) {
        return false;
    }
    list.push(value.to_string());
    if list.len() > max {
        list.remove(0);
    }
    true
}

impl Seen {
    /// Reads `file` when it exists; an unreadable file starts the lists over.
    pub fn open(file: PathBuf) -> Seen {
        let stored: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        Seen { tools: strings(&stored, "tools"), projects: strings(&stored, "projects"), file }
    }

    pub fn record(&mut self, event: &Event) {
        let tool = TOOL_EVENTS.contains(&event.event.as_str()) && add(&mut self.tools, &event.tool, MAX_TOOLS);
        let project = add(&mut self.projects, &event.cwd, MAX_PROJECTS);
        if tool || project {
            // Without the file the choices only do not survive a restart.
            if let Some(dir) = self.file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&self.file, json!({ "tools": self.tools, "projects": self.projects }).to_string());
        }
    }

    /// The lists, sorted, as the page wants them.
    pub fn lists(&self) -> Value {
        let sorted = |list: &Vec<String>| {
            let mut list = list.clone();
            list.sort();
            list
        };
        json!({ "tools": sorted(&self.tools), "projects": sorted(&self.projects) })
    }
}
