//! Downloads the installer of a release, checks it against what the release announced and starts it. The errors are
//! in English: they only go to `app.log`, never to the person.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};

use super::release::{Release, Version, DOWNLOAD_PREFIX};
use crate::settings::Settings;
use crate::win::{hash, http};

/// Every installer file name starts with this; `clean_leftovers` relies on it.
const PREFIX: &str = "ClaudeCodeArgbStatus-Setup-";
const SUFFIX: &str = ".exe";

/// The largest installer we accept, announced size included.
const MAX_SIZE: u64 = 64 * 1024 * 1024;

/// What the installer is started with: no windows, no restart of Windows, and the app is launched again when it
/// finishes (the installer closes the running one to replace the files).
pub const INSTALLER_ARGS: [&str; 4] = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"];

/// Where installers are kept: a folder of the user's own (`<home>/updates`), not `%TEMP%`, which may be shared and
/// where another user could plant or swap the file between the check and the run.
pub fn installer_dir() -> PathBuf {
    Settings::from_env().home.join("updates")
}

/// `<home>/updates/ClaudeCodeArgbStatus-Setup-<version>.exe`.
pub fn installer_path(version: Version) -> PathBuf {
    installer_dir().join(format!("{PREFIX}{version}{SUFFIX}"))
}

/// Succeeds only when the file has exactly the announced size and the announced SHA-256. A release without a digest
/// cannot be verified, so it fails.
pub fn verify(path: &Path, release: &Release) -> Result<()> {
    let len = fs::metadata(path).with_context(|| format!("reading {}", path.display()))?.len();
    // A real installer is never empty, so an announced size of 0 never matches.
    if len == 0 || len != release.size {
        bail!("the downloaded file has a different size than the release");
    }
    let Some(expected) = release.sha256 else {
        bail!("the release has no SHA-256 to check the file against");
    };
    if hash::sha256_file(path)? != expected {
        bail!("the downloaded file does not match the release SHA-256");
    }
    Ok(())
}

/// Deletes the installers of earlier updates from `dir`; every other file stays.
pub fn clean_leftovers(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with(PREFIX) && name.ends_with(SUFFIX) && entry.path().is_file() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Downloads the installer, verifies it and starts it without waiting: the installer closes this process, so it must
/// not be our child in any way that dies with us. A file that fails verification is deleted and never run.
pub fn install(release: &Release, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
    // The release parser already insists on this prefix; checking again keeps this function safe on its own.
    if !release.url.starts_with(DOWNLOAD_PREFIX) {
        bail!("the installer address is not one of this project's release downloads");
    }
    if release.size == 0 || release.size > MAX_SIZE {
        bail!("the release reports an installer size that is not acceptable");
    }
    let path = installer_path(release.version);
    fs::create_dir_all(installer_dir()).context("creating the updates folder")?;
    // The download only creates files; a leftover of an earlier try is removed first.
    let _ = fs::remove_file(&path);
    // Never more than the release announced: `verify` would reject anything else anyway.
    http::download(&release.url, &path, release.size, progress)?;
    verify_or_delete(&path, release)?;
    run_installer(&path)
}

/// `verify`, deleting the file when it fails so it can never be run; the error is verify's, whether or not the
/// delete worked.
fn verify_or_delete(path: &Path, release: &Release) -> Result<()> {
    let result = verify(path, release);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn run_installer(path: &Path) -> Result<()> {
    let mut command = Command::new(path);
    command.args(INSTALLER_ARGS);
    command.creation_flags(DETACHED_PROCESS.0 | CREATE_NEW_PROCESS_GROUP.0);
    // Dropping the `Child` neither waits for it nor kills it.
    command.spawn().with_context(|| format!("starting {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("argb-status-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const CONTENT: &[u8] = b"pretend this is an installer";

    fn release(size: u64, sha256: Option<[u8; 32]>) -> Release {
        Release {
            version: Version(1, 2, 3),
            url: format!("{DOWNLOAD_PREFIX}v1.2.3/ClaudeCodeArgbStatus-Setup-1.2.3.exe"),
            size,
            sha256,
        }
    }

    /// Writes `content` and returns the path with the hash of what is there.
    fn file_with(tmp: &TempDir, content: &[u8]) -> (PathBuf, [u8; 32]) {
        let path = tmp.0.join("setup.exe");
        fs::write(&path, content).unwrap();
        let digest = hash::sha256_file(&path).unwrap();
        (path, digest)
    }

    /// The whole error chain as text.
    fn why(result: Result<()>) -> String {
        format!("{:#}", result.unwrap_err())
    }

    #[test]
    fn verify_accepts_the_matching_file() {
        let tmp = TempDir::new("install-ok");
        let (path, digest) = file_with(&tmp, CONTENT);
        verify(&path, &release(CONTENT.len() as u64, Some(digest))).unwrap();
    }

    #[test]
    fn verify_rejects_a_wrong_size_a_wrong_hash_and_a_missing_hash() {
        let tmp = TempDir::new("install-bad");
        let (path, digest) = file_with(&tmp, CONTENT);
        let size = CONTENT.len() as u64;

        let wrong_size = why(verify(&path, &release(size + 1, Some(digest))));
        assert!(wrong_size.contains("different size"), "{wrong_size}");

        let zero_size = why(verify(&path, &release(0, Some(digest))));
        assert!(zero_size.contains("different size"), "{zero_size}");

        let mut other = digest;
        other[31] ^= 1;
        let wrong_hash = why(verify(&path, &release(size, Some(other))));
        assert!(wrong_hash.contains("does not match"), "{wrong_hash}");

        let no_hash = why(verify(&path, &release(size, None)));
        assert!(no_hash.contains("no SHA-256"), "{no_hash}");

        let missing = why(verify(&tmp.0.join("nope.exe"), &release(size, Some(digest))));
        assert!(missing.contains("nope.exe"), "{missing}");
    }

    #[test]
    fn an_empty_file_is_rejected_even_when_the_release_announces_nothing() {
        let tmp = TempDir::new("install-empty");
        let (path, digest) = file_with(&tmp, b"");
        assert!(verify(&path, &release(0, Some(digest))).is_err());
    }

    #[test]
    fn a_file_that_fails_verification_is_deleted() {
        let tmp = TempDir::new("install-delete");
        let (path, mut digest) = file_with(&tmp, CONTENT);
        digest[0] ^= 1;
        let err = why(verify_or_delete(&path, &release(CONTENT.len() as u64, Some(digest))));
        assert!(err.contains("does not match"), "{err}");
        assert!(!path.exists(), "the bad file is gone");
    }

    #[test]
    fn a_file_that_passes_verification_is_kept() {
        let tmp = TempDir::new("install-keep");
        let (path, digest) = file_with(&tmp, CONTENT);
        verify_or_delete(&path, &release(CONTENT.len() as u64, Some(digest))).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn an_html_error_page_is_rejected() {
        let tmp = TempDir::new("install-html");
        let (path, _) = file_with(&tmp, b"<html><body>429 Too Many Requests</body></html>");
        // What the real release announced, none of which the error page matches.
        assert!(verify(&path, &release(1_234_567, Some([0xab; 32]))).is_err());
    }

    #[test]
    fn clean_leftovers_removes_only_our_installers() {
        let tmp = TempDir::new("install-clean");
        let old = tmp.0.join("ClaudeCodeArgbStatus-Setup-0.4.1.exe");
        let new = tmp.0.join("ClaudeCodeArgbStatus-Setup-0.4.2.exe");
        let others = [
            tmp.0.join("outro.txt"),
            tmp.0.join("OtherApp-Setup-1.0.0.exe"),
            tmp.0.join("ClaudeCodeArgbStatus-Setup-0.4.3.exe.part"),
            tmp.0.join("ClaudeCodeArgbStatus.exe"),
        ];
        for file in [&old, &new].into_iter().chain(&others) {
            fs::write(file, b"x").unwrap();
        }
        clean_leftovers(&tmp.0);
        assert!(!old.exists());
        assert!(!new.exists());
        for file in &others {
            assert!(file.exists(), "{} must stay", file.display());
        }
    }

    #[test]
    fn installer_args_are_the_ones_the_plan_fixes() {
        assert_eq!(INSTALLER_ARGS, ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"]);
    }

    #[test]
    fn the_installer_lives_in_the_users_folder_under_a_name_clean_leftovers_knows() {
        let path = installer_path(Version(1, 2, 3));
        assert_eq!(path.parent().unwrap(), installer_dir());
        assert_ne!(installer_dir(), std::env::temp_dir());
        assert_eq!(path.file_name().unwrap(), "ClaudeCodeArgbStatus-Setup-1.2.3.exe");
    }

    #[test]
    fn install_rejects_an_unacceptable_size_before_downloading() {
        let mut called = false;
        let mut progress = |_, _| called = true;
        for size in [0, MAX_SIZE + 1] {
            let err = why(install(&release(size, Some([0; 32])), &mut progress));
            assert!(err.contains("not acceptable"), "{err}");
        }
        assert!(!called);
    }

    #[test]
    fn install_rejects_an_address_outside_the_release_downloads() {
        let mut called = false;
        let mut progress = |_, _| called = true;
        for url in [
            "https://example.invalid/setup.exe",
            "http://github.com/medeiroz/claude-code-argb-status/releases/download/v1.2.3/x.exe",
            "https://github.com/someone-else/claude-code-argb-status/releases/download/v1.2.3/x.exe",
        ] {
            let mut r = release(10, Some([0; 32]));
            r.url = url.to_string();
            let err = why(install(&r, &mut progress));
            assert!(err.contains("release downloads"), "{err}");
        }
        assert!(!called);
    }

    /// Network: the whole path of an update except running the installer, against the latest real release. Run it
    /// by hand with `cargo test --locked -- --ignored the_latest_real_release`.
    #[test]
    #[ignore = "needs the network"]
    fn the_latest_real_release_downloads_and_verifies() {
        use crate::update::release::{parse_release, RELEASE_API};

        let body = http::get(RELEASE_API, 1024 * 1024).unwrap();
        let release = parse_release(&body).unwrap().expect("the latest release has an installer");
        assert!(release.sha256.is_some(), "the release announces a digest");
        let tmp = TempDir::new("real-release");
        let path = tmp.0.join("setup.exe");
        let mut last = 0;
        http::download(&release.url, &path, release.size, &mut |done, _| last = done).unwrap();
        // A limit below the real size is refused, and nothing is left behind.
        let small = tmp.0.join("small.exe");
        assert!(http::download(&release.url, &small, release.size - 1, &mut |_, _| {}).is_err());
        assert!(!small.exists());
        assert_eq!(last, release.size);
        verify(&path, &release).unwrap();
        // The same file with one byte changed must not pass.
        let mut bytes = fs::read(&path).unwrap();
        bytes[0] ^= 1;
        fs::write(&path, bytes).unwrap();
        assert!(verify(&path, &release).is_err());
    }
}
