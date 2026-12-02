//! Self-update from GitHub releases: the short-lived `--update` process (`run`, `run_now`). `release`, `schedule` and
//! `options` are pure logic; what talks to the system (`install`, `popup`, `launcher`) is behind `cfg(windows)`.

#[cfg(windows)]
pub mod launcher;
pub mod options;
pub mod release;
pub mod schedule;

/// Exit code of `--update` asking the tray to try again in an hour (any failed step: the network, a bad answer, a checksum that did not match).
pub const EXIT_RETRY: i32 = 2;

#[cfg(windows)]
pub mod install;
#[cfg(windows)]
pub mod popup;

use options::Options;
use release::{Release, Version};
use schedule::State;

/// Whether to ask GitHub now: only a release build (it knows its version), with "check for updates" on, on a day the
/// schedule says is due.
pub fn should_check(options: &Options, state: &State, current: Option<Version>, now: u64) -> bool {
    current.is_some() && options.check_updates && state.due(now)
}

/// The release, only when its version is strictly greater than `current`.
pub fn newer(release: Option<Release>, current: Version) -> Option<Release> {
    release.filter(|r| r.version > current)
}

/// Whether a release found by the daily check is installed without asking: both options on, a checksum to verify it
/// against, and not a forced debug run (those only ever show the offer).
pub fn installs_silently(options: &Options, release: &Release, forced: bool) -> bool {
    !forced && options.check_updates && options.auto_update && release.sha256.is_some()
}

/// Counts the failure; asks for a retry only while attempts remain today.
pub fn exit_code_after_failure(state: &mut State, now: u64) -> i32 {
    if state.failed(now) {
        EXIT_RETRY
    } else {
        0
    }
}

/// What a manual check found.
#[derive(Debug, PartialEq, Eq)]
pub enum Manual {
    UpToDate,
    Offer(Release),
    Failed(String),
}

pub fn manual_outcome(fetched: anyhow::Result<Option<Release>>, current: Version) -> Manual {
    match fetched {
        Ok(release) => newer(release, current).map_or(Manual::UpToDate, Manual::Offer),
        Err(e) => Manual::Failed(format!("{e:#}")),
    }
}

/// Whether this build can look for updates: a release build (it knows its version), or a debug build told one through
/// `ARGB_STATUS_UPDATE_CURRENT`.
pub fn can_check() -> bool {
    current_version().0.is_some()
}

/// The version to compare against, and whether the run is forced (schedule ignored, state untouched). Debug builds
/// read `ARGB_STATUS_UPDATE_CURRENT` (e.g. `0.0.1`) so the offer can be seen without a new release; release builds
/// never do.
fn current_version() -> (Option<Version>, bool) {
    #[cfg(debug_assertions)]
    if let Some(version) = std::env::var("ARGB_STATUS_UPDATE_CURRENT").ok().and_then(|text| Version::parse(&text)) {
        return (Some(version), true);
    }
    (release::current(), false)
}

/// The largest release document we read; a real one is a few KiB.
#[cfg(windows)]
const MAX_RELEASE_JSON: usize = 1024 * 1024;

/// Asks GitHub for the latest stable release; `None` when it has no installer we would accept.
#[cfg(windows)]
fn fetch_latest() -> anyhow::Result<Option<Release>> {
    let body = crate::win::http::get(release::RELEASE_API, MAX_RELEASE_JSON)?;
    release::parse_release(&body)
}

/// Runs the daily `--update` process and returns its exit code: `EXIT_RETRY` after a failure that may be retried today,
/// 0 otherwise (including when another `--update` is already running).
#[cfg(windows)]
pub fn run() -> anyhow::Result<i32> {
    use crate::win::instance::{claim, UPDATE_MUTEX};

    let Some(_claim) = claim(UPDATE_MUTEX) else {
        return Ok(0);
    };
    let home = crate::settings::Settings::from_env().home;
    install::clean_leftovers(&install::installer_dir());

    let options = options::load_options(&home);
    let mut state = options::load_state(&home);
    let now = schedule::unix_now();
    let (current, forced) = current_version();
    // Forced runs ignore the calendar and leave the state file alone, so they never delay the check of the installed
    // program.
    let always_due = State::default();
    let schedule = if forced { &always_due } else { &state };
    if !should_check(&options, schedule, current, now) {
        return Ok(0);
    }
    let Some(current) = current else {
        return Ok(0);
    };

    crate::log::log(&home, "update: checking for a new release");
    match check(&home, &options, &mut state, forced, current, now) {
        Ok(()) => Ok(0),
        Err(e) => {
            crate::log::log(&home, &format!("update: failed: {e:#}"));
            // A failure (query, download or verification) does not use up the day: only the failure tally moves.
            let code = exit_code_after_failure(&mut state, now);
            if !forced {
                save_state(&home, &state);
            }
            Ok(code)
        }
    }
}

/// `--update --now`, started by the settings page's "Check now" button. Unlike the daily check it ignores the schedule
/// and the "check for updates" option, never installs without asking, and always answers in a message box: the offer,
/// that nothing newer exists, or why the check failed. A check that reached GitHub counts as the day's check.
#[cfg(windows)]
pub fn run_now() -> anyhow::Result<i32> {
    use crate::win::instance::{claim, UPDATE_MUTEX};

    let texts = crate::i18n::current();
    let Some(_claim) = claim(UPDATE_MUTEX) else {
        popup::show_message(texts.update_in_progress);
        return Ok(0);
    };
    let (Some(current), forced) = current_version() else {
        return Ok(0);
    };
    let home = crate::settings::Settings::from_env().home;
    install::clean_leftovers(&install::installer_dir());
    crate::log::log(&home, "update: checking for a new release (asked by the person)");
    let mut state = options::load_state(&home);
    let now = schedule::unix_now();
    match manual_outcome(fetch_latest(), current) {
        Manual::UpToDate => {
            record_check(&home, &mut state, !forced, now);
            popup::show_message(&(texts.update_up_to_date)(&current.to_string()));
        }
        Manual::Offer(release) => {
            crate::log::log(&home, &format!("update: version {} found", release.version));
            record_check(&home, &mut state, !forced, now);
            offer(&home, &release, current);
        }
        Manual::Failed(error) => {
            crate::log::log(&home, &format!("update: failed: {error}"));
            popup::show_message(&format!("{} {error}", texts.update_check_failed));
        }
    }
    Ok(0)
}

/// Asks GitHub and acts on the answer. A successful check is recorded (and saved, unless `forced`), except that a
/// silent install records it only once the installer started, so a failed download or verification does not use up
/// the day.
#[cfg(windows)]
fn check(
    home: &std::path::Path,
    options: &Options,
    state: &mut State,
    forced: bool,
    current: Version,
    now: u64,
) -> anyhow::Result<()> {
    let Some(release) = newer(fetch_latest()?, current) else {
        crate::log::log(home, "update: already on the latest version");
        record_check(home, state, !forced, now);
        return Ok(());
    };
    crate::log::log(home, &format!("update: version {} found", release.version));

    // No window at all in the silent path: the person did not ask for anything, and the installer restarts the app.
    if installs_silently(options, &release, forced) {
        crate::log::log(home, &format!("update: downloading {}", release.url));
        install::install(&release, &mut |_, _| {})?;
        crate::log::log(home, "update: installer started in the background");
        record_check(home, state, !forced, now);
        return Ok(());
    }

    record_check(home, state, !forced, now);
    offer(home, &release, current);
    Ok(())
}

/// Asks the person about `release` and does what they answered. Without a checksum the release is never installed
/// from here: the only thing offered is its page.
#[cfg(windows)]
fn offer(home: &std::path::Path, release: &Release, current: Version) {
    match popup::offer(release, current) {
        popup::Offer::Install => {
            crate::log::log(home, &format!("update: downloading {}", release.url));
            match install::install(release, &mut |_, _| {}) {
                Ok(()) => crate::log::log(home, "update: installer started in the background"),
                Err(e) => {
                    crate::log::log(home, &format!("update: failed: {e:#}"));
                    popup::show_message(&format!("{} {e:#}", crate::i18n::current().update_install_failed));
                }
            }
        }
        popup::Offer::OpenPage => crate::win::shell::open(&release::release_page_url(release)),
        popup::Offer::Later => {}
    }
}

#[cfg(windows)]
fn record_check(home: &std::path::Path, state: &mut State, persist: bool, now: u64) {
    state.checked(now);
    if persist {
        save_state(home, state);
    }
}

/// A failure to save is only logged: the check itself went on.
#[cfg(windows)]
fn save_state(home: &std::path::Path, state: &State) {
    if let Err(e) = options::save_state(home, state) {
        crate::log::log(home, &format!("update: {e:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use options::Options;
    use release::{Release, Version};
    use schedule::{State, DAY, MAX_FAILURES};

    /// Midnight of an arbitrary day, so "same day" arithmetic is exact.
    const T: u64 = 20_000 * DAY;

    fn release(version: Version) -> Release {
        Release { version, url: "https://example.invalid/setup.exe".to_string(), size: 1, sha256: None }
    }

    #[test]
    fn should_check_needs_a_release_build_the_option_and_a_due_day() {
        let on = Options::default();
        let off = Options { check_updates: false, ..Options::default() };
        let current = Some(Version(0, 1, 2));
        let fresh = State::default();
        let mut checked = State::default();
        checked.checked(T);

        assert!(should_check(&on, &fresh, current, T));
        assert!(!should_check(&on, &fresh, None, T), "local build");
        assert!(!should_check(&off, &fresh, current, T), "option off");
        assert!(!should_check(&on, &checked, current, T + DAY - 1), "checked today");
        assert!(should_check(&on, &checked, current, T + DAY));
    }

    #[test]
    fn only_a_greater_version_is_newer() {
        let current = Version(0, 1, 9);
        assert_eq!(newer(None, current), None);
        assert_eq!(newer(Some(release(Version(0, 1, 9))), current), None);
        assert_eq!(newer(Some(release(Version(0, 1, 8))), current), None);
        assert_eq!(newer(Some(release(Version(0, 0, 99))), current), None);
        assert_eq!(newer(Some(release(Version(0, 1, 10))), current), Some(release(Version(0, 1, 10))));
        assert_eq!(newer(Some(release(Version(1, 0, 0))), current), Some(release(Version(1, 0, 0))));
    }

    #[test]
    fn a_manual_check_reports_up_to_date_an_offer_or_a_failure() {
        let current = Version(0, 1, 9);
        assert_eq!(manual_outcome(Ok(None), current), Manual::UpToDate);
        assert_eq!(manual_outcome(Ok(Some(release(Version(0, 1, 9)))), current), Manual::UpToDate, "same version");
        assert_eq!(manual_outcome(Ok(Some(release(Version(0, 1, 8)))), current), Manual::UpToDate, "older release");
        assert_eq!(
            manual_outcome(Ok(Some(release(Version(0, 1, 10)))), current),
            Manual::Offer(release(Version(0, 1, 10)))
        );
        match manual_outcome(Err(anyhow::anyhow!("offline")), current) {
            Manual::Failed(text) => assert!(text.contains("offline"), "{text}"),
            other => panic!("expected a failure, got {other:?}"),
        }
    }

    #[test]
    fn a_failure_asks_for_a_retry_only_while_attempts_remain() {
        let mut state = State::default();
        for attempt in 1..MAX_FAILURES {
            assert_eq!(exit_code_after_failure(&mut state, T + attempt as u64), EXIT_RETRY);
        }
        assert_eq!(exit_code_after_failure(&mut state, T + 100), 0);
        assert_eq!(state.failures, MAX_FAILURES);
        // A new day starts a new tally.
        assert_eq!(exit_code_after_failure(&mut state, T + DAY), EXIT_RETRY);
        assert_eq!(state.failures, 1);
    }

    #[test]
    fn silent_install_needs_both_options_a_checksum_and_a_real_run() {
        let on = Options::default();
        let ask = Options { auto_update: false, ..Options::default() };
        let mut verifiable = release(Version(0, 2, 0));
        verifiable.sha256 = Some([1; 32]);
        let unverifiable = release(Version(0, 2, 0));

        assert!(installs_silently(&on, &verifiable, false));
        assert!(!installs_silently(&ask, &verifiable, false), "autoUpdate off");
        assert!(!installs_silently(&Options { check_updates: false, ..on.clone() }, &verifiable, false));
        assert!(!installs_silently(&on, &unverifiable, false), "no checksum");
        assert!(!installs_silently(&on, &verifiable, true), "forced debug run only shows the offer");
    }
}
