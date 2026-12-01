//! Muted projects: the rule of the longest folder prefix wins.

use crate::config::Config;

fn normalize(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// True when the session's folder is, or is inside, a muted project.
pub fn project_muted(config: &Config, cwd: &str) -> bool {
    let folder = normalize(cwd);
    config
        .projects
        .iter()
        .filter(|(path, _)| {
            let path = normalize(path);
            folder == path || folder.starts_with(&format!("{path}/"))
        })
        .max_by_key(|(path, _)| path.len())
        .is_some_and(|(_, project)| project.mute)
}
