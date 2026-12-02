//! Version numbers and the GitHub "latest release" document. Pure logic: no
//! network and no files.

use anyhow::Context;
use serde::Deserialize;
use std::fmt;

/// Where the newest stable release is published.
pub const RELEASE_API: &str =
    "https://api.github.com/repos/medeiroz/claude-code-argb-status/releases/latest";

/// Every installer URL must start with this, followed by `<tag>/<asset name>`.
pub const DOWNLOAD_PREFIX: &str =
    "https://github.com/medeiroz/claude-code-argb-status/releases/download/";

/// `major.minor.patch`; the derived order compares field by field, so
/// `0.1.10 > 0.1.9`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// Accepts `1.2.3` and `v1.2.3`; anything else (two parts, four parts,
    /// signs, suffixes, empty text) is `None`.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|part| {
            // `u32::from_str` also takes a leading `+`; we want digits only.
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            part.parse::<u32>().ok()
        });
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The version of this build. Only release builds know it (`build.rs` sets
/// `APP_VERSION`); a local build, or an empty value, gives `None` and the
/// updater stays off.
pub fn current() -> Option<Version> {
    option_env!("APP_VERSION").and_then(Version::parse)
}

/// A stable release with an installer we are willing to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub url: String,
    pub size: u64,
    /// From the asset's `digest` field; `None` when absent or malformed.
    pub sha256: Option<[u8; 32]>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReleaseDoc {
    tag_name: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<AssetDoc>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AssetDoc {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

/// Reads the body of `RELEASE_API`.
///
/// `Err`: not JSON, or no `tag_name` (what an API error body looks like).
/// `Ok(None)`: a release we must not install: draft, prerelease, a tag that is
/// not `X.Y.Z`, no matching installer asset, or a download URL that is not
/// exactly `DOWNLOAD_PREFIX + tag + "/" + asset name`.
pub fn parse_release(json: &[u8]) -> anyhow::Result<Option<Release>> {
    let doc: ReleaseDoc = serde_json::from_slice(json).context("invalid release JSON")?;
    let tag = doc.tag_name.context("release JSON has no tag_name")?;
    if doc.draft || doc.prerelease {
        return Ok(None);
    }
    let Some(version) = Version::parse(&tag) else {
        return Ok(None);
    };
    // The workflow names the installer after the release number, so a mismatch means it is not ours.
    let name = format!("ClaudeCodeArgbStatus-Setup-{version}.exe");
    let Some(asset) = doc.assets.into_iter().find(|a| a.name == name) else {
        return Ok(None);
    };
    if asset.browser_download_url != format!("{DOWNLOAD_PREFIX}{tag}/{name}") {
        return Ok(None);
    }
    Ok(Some(Release {
        version,
        url: asset.browser_download_url,
        size: asset.size,
        sha256: asset.digest.as_deref().and_then(parse_digest),
    }))
}

/// The release's web page, offered when there is no checksum to install from.
pub fn release_page_url(release: &Release) -> String {
    format!("https://github.com/medeiroz/claude-code-argb-status/releases/tag/v{}", release.version)
}

/// `sha256:` followed by exactly 64 hex digits.
fn parse_digest(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:")?.as_bytes();
    if hex.len() != 64 {
        return None;
    }
    let nibble = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = nibble(hex[2 * i])? << 4 | nibble(hex[2 * i + 1])?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shape of `GET /repos/.../releases/latest`, trimmed to the fields we read.
    const RELEASE: &str = r#"{
        "tag_name": "v0.1.2",
        "name": "v0.1.2",
        "draft": false,
        "prerelease": false,
        "assets": [
            {
                "name": "ClaudeCodeArgbStatus-Setup-0.1.2.exe",
                "state": "uploaded",
                "size": 6004847,
                "digest": "sha256:8a05c4546266bbf047bab1f4a535d8bd866102cc1d5b957791cb186a391dd3ab",
                "browser_download_url": "https://github.com/medeiroz/claude-code-argb-status/releases/download/v0.1.2/ClaudeCodeArgbStatus-Setup-0.1.2.exe"
            }
        ]
    }"#;

    fn parse(json: &str) -> anyhow::Result<Option<Release>> {
        parse_release(json.as_bytes())
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(Version::parse("0.1.10").unwrap() > Version::parse("0.1.9").unwrap());
        assert!(Version::parse("1.0.0").unwrap() > Version::parse("0.99.99").unwrap());
        assert_eq!(Version::parse("v0.1.5"), Some(Version(0, 1, 5)));
        assert_eq!(Version(0, 1, 5).to_string(), "0.1.5");
        assert_eq!(Version::parse("1.2"), None);
        assert_eq!(Version::parse("1.2.3.4"), None);
        assert_eq!(Version::parse("nightly"), None);
        assert_eq!(Version::parse("1.2.x"), None);
        assert_eq!(Version::parse("1.+2.3"), None);
        assert_eq!(Version::parse("1..3"), None);
        assert_eq!(Version::parse(""), None);
    }

    #[test]
    fn a_normal_release_is_parsed() {
        let release = parse(RELEASE).unwrap().unwrap();
        assert_eq!(release.version, Version(0, 1, 2));
        assert_eq!(
            release.url,
            "https://github.com/medeiroz/claude-code-argb-status/releases/download/v0.1.2/ClaudeCodeArgbStatus-Setup-0.1.2.exe"
        );
        assert_eq!(release.size, 6004847);
        let sha = release.sha256.unwrap();
        assert_eq!(sha.len(), 32);
        assert_eq!(sha[0], 0x8a);
        assert_eq!(sha[31], 0xab);
    }

    #[test]
    fn a_digest_that_is_missing_or_malformed_gives_none() {
        let good = "sha256:8a05c4546266bbf047bab1f4a535d8bd866102cc1d5b957791cb186a391dd3ab";
        for bad in [
            "sha1:8a05c4546266bbf047bab1f4a535d8bd866102cc",
            "sha256:8a05",
            "sha256:zz05c4546266bbf047bab1f4a535d8bd866102cc1d5b957791cb186a391dd3ab",
            "8a05c4546266bbf047bab1f4a535d8bd866102cc1d5b957791cb186a391dd3ab",
            "",
        ] {
            let json = RELEASE.replace(good, bad);
            let release = parse(&json).unwrap().unwrap();
            assert_eq!(release.sha256, None, "{bad}");
        }
        let json = RELEASE.replace(&format!("\"digest\": \"{good}\","), "");
        assert!(!json.contains("digest"));
        let release = parse(&json).unwrap().unwrap();
        assert_eq!(release.sha256, None);
        assert_eq!(release.version, Version(0, 1, 2));
    }

    #[test]
    fn draft_prerelease_foreign_url_or_missing_asset_are_ignored() {
        let cases = [
            RELEASE.replace("\"draft\": false", "\"draft\": true"),
            RELEASE.replace("\"prerelease\": false", "\"prerelease\": true"),
            RELEASE.replace("github.com/medeiroz", "github.com/someone-else"),
            RELEASE.replace("releases/download/v0.1.2/", "releases/download/v0.1.3/"),
            RELEASE.replace("https://github.com/", "http://github.com/"),
            RELEASE.replace(
                "-Setup-0.1.2.exe\",\n                \"state",
                "-Portable-0.1.2.zip\",\n                \"state",
            ),
            RELEASE.replace(
                "\"v0.1.2\",\n        \"name\"",
                "\"nightly\",\n        \"name\"",
            ),
            RELEASE.replace(
                "\"v0.1.2\",\n        \"name\"",
                "\"v0.1\",\n        \"name\"",
            ),
            RELEASE.replace("\"assets\": [", "\"assets\": [], \"old_assets\": ["),
            RELEASE.replace(
                "ClaudeCodeArgbStatus-Setup-0.1.2.exe\",\n                \"state",
                "ClaudeCodeArgbStatus-Setup-0.1.9.exe\",\n                \"state",
            ),
        ];
        for json in cases {
            assert!(parse(&json).unwrap().is_none(), "{json}");
        }
        assert!(parse(r#"{"tag_name": "v0.1.2"}"#).unwrap().is_none());
    }

    #[test]
    fn an_api_error_body_is_an_error() {
        assert!(parse(r#"{"message": "Not Found", "status": "404"}"#).is_err());
        assert!(parse(r#"{"message": "API rate limit exceeded"}"#).is_err());
        assert!(parse("not json").is_err());
        assert!(parse("").is_err());
        assert!(parse("[]").is_err());
    }

    #[test]
    fn current_follows_the_build_env() {
        assert_eq!(
            current().map(|v| v.to_string()).as_deref(),
            option_env!("APP_VERSION")
        );
    }

    #[test]
    fn the_release_page_is_the_tag_page() {
        let release = parse(RELEASE).unwrap().unwrap();
        assert_eq!(
            release_page_url(&release),
            "https://github.com/medeiroz/claude-code-argb-status/releases/tag/v0.1.2"
        );
    }

    #[test]
    fn the_asset_must_carry_this_projects_name() {
        // An installer of the sibling project, even with a matching URL, is not ours.
        let other = RELEASE.replace("ClaudeCodeArgbStatus-Setup", "MchoseAudioSwitcher-Setup");
        assert!(parse(&other).unwrap().is_none());
    }
}
