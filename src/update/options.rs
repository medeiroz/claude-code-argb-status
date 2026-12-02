//! The two small files of the updater, kept apart from `config.json` (validated in depth) and `app.json` (rewritten
//! whole by the first run): `update-options.json` holds what the person chose and is written by the service,
//! `update-state.json` holds the schedule and is written by the `--update` process. Both sit in the settings folder
//! and a missing, empty or corrupt file just means the defaults.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::path::Path;

use super::schedule::State;

const OPTIONS_FILE: &str = "update-options.json";
const STATE_FILE: &str = "update-state.json";

/// What the person chose on the settings page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    /// Look for new releases once a day.
    pub check_updates: bool,
    /// Install a release found without asking first.
    pub auto_update: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { check_updates: true, auto_update: true }
    }
}

pub fn load_options(home: &Path) -> Options {
    load(home, OPTIONS_FILE)
}

pub fn save_options(home: &Path, options: &Options) -> anyhow::Result<()> {
    save(home, OPTIONS_FILE, options)
}

pub fn load_state(home: &Path) -> State {
    load(home, STATE_FILE)
}

pub fn save_state(home: &Path, state: &State) -> anyhow::Result<()> {
    save(home, STATE_FILE, state)
}

/// Anything unreadable gives the defaults: the updater must not stop working because of a damaged file.
fn load<T: for<'de> Deserialize<'de> + Default>(home: &Path, file: &str) -> T {
    std::fs::read(home.join(file)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Replaces the file in one step, so the other process never reads half of it.
fn save<T: Serialize>(home: &Path, file: &str, value: &T) -> anyhow::Result<()> {
    std::fs::create_dir_all(home).with_context(|| format!("cannot create {}", home.display()))?;
    // The process id keeps the service and the `--update` process from sharing a temporary file.
    let tmp = home.join(format!("{file}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, format!("{}\n", serde_json::to_string_pretty(value)?)).with_context(|| format!("cannot write {file}"))?;
    std::fs::rename(&tmp, home.join(file)).with_context(|| format!("cannot replace {file}")).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of its own, removed at the end (the files are tiny, so a leak on a failed test is harmless).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!("argb-status-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const JUNK: [&str; 7] = ["", "{", "null", "\"text\"", "[]", r#"{"checkUpdates":"sim"}"#, r#"{"autoUpdate":1}"#];

    #[test]
    fn the_defaults_check_and_install() {
        assert_eq!(Options::default(), Options { check_updates: true, auto_update: true });
    }

    #[test]
    fn a_missing_options_file_loads_the_defaults() {
        let tmp = TempDir::new("options-missing");
        assert_eq!(load_options(&tmp.0), Options::default());
        assert_eq!(load_options(&tmp.0.join("not-there")), Options::default());
    }

    #[test]
    fn a_corrupt_options_file_loads_the_defaults() {
        let tmp = TempDir::new("options-corrupt");
        for junk in JUNK {
            std::fs::write(tmp.0.join(OPTIONS_FILE), junk).unwrap();
            assert_eq!(load_options(&tmp.0), Options::default(), "{junk:?}");
        }
    }

    #[test]
    fn an_empty_object_loads_the_defaults_and_a_missing_field_keeps_its_default() {
        let tmp = TempDir::new("options-partial");
        std::fs::write(tmp.0.join(OPTIONS_FILE), "{}").unwrap();
        assert_eq!(load_options(&tmp.0), Options::default());
        std::fs::write(tmp.0.join(OPTIONS_FILE), r#"{"checkUpdates":false}"#).unwrap();
        assert_eq!(load_options(&tmp.0), Options { check_updates: false, auto_update: true });
    }

    #[test]
    fn options_round_trip_and_the_folder_is_created() {
        let tmp = TempDir::new("options-round-trip");
        let home = tmp.0.join("new-home");
        let options = Options { check_updates: false, auto_update: false };
        save_options(&home, &options).unwrap();
        assert_eq!(load_options(&home), options);
        let text = std::fs::read_to_string(home.join(OPTIONS_FILE)).unwrap();
        assert!(text.contains("\"checkUpdates\"") && text.contains("\"autoUpdate\""), "{text}");
        // The temporary file is gone after the rename.
        let names: Vec<_> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn saving_over_a_corrupt_file_replaces_it() {
        let tmp = TempDir::new("options-replace");
        std::fs::write(tmp.0.join(OPTIONS_FILE), "{").unwrap();
        save_options(&tmp.0, &Options { check_updates: true, auto_update: false }).unwrap();
        assert_eq!(load_options(&tmp.0), Options { check_updates: true, auto_update: false });
    }

    #[test]
    fn a_missing_or_corrupt_state_file_loads_the_defaults() {
        let tmp = TempDir::new("state-corrupt");
        assert_eq!(load_state(&tmp.0), State::default());
        for junk in ["", "{", "null", "\"text\"", "[]", r#"{"lastCheck":-1}"#, r#"{"failures":"x"}"#, r#"{"failures":999}"#] {
            std::fs::write(tmp.0.join(STATE_FILE), junk).unwrap();
            assert_eq!(load_state(&tmp.0), State::default(), "{junk:?}");
        }
    }

    #[test]
    fn an_empty_state_object_loads_the_defaults() {
        let tmp = TempDir::new("state-empty");
        std::fs::write(tmp.0.join(STATE_FILE), "{}").unwrap();
        assert_eq!(load_state(&tmp.0), State::default());
    }

    #[test]
    fn state_round_trips() {
        let tmp = TempDir::new("state-round-trip");
        let state = State { last_check: 1_700_000_000, failures: 2, failures_day: 19_000 };
        save_state(&tmp.0, &state).unwrap();
        assert_eq!(load_state(&tmp.0), state);
    }

    #[test]
    fn the_two_files_do_not_touch_each_other() {
        let tmp = TempDir::new("two-files");
        save_options(&tmp.0, &Options { check_updates: false, auto_update: false }).unwrap();
        save_state(&tmp.0, &State { last_check: 9, ..State::default() }).unwrap();
        assert_eq!(load_options(&tmp.0), Options { check_updates: false, auto_update: false });
        assert_eq!(load_state(&tmp.0).last_check, 9);
    }
}
