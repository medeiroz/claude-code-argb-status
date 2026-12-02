//! The questions and answers of the `--update` process, as plain Windows message boxes (the process has no window of
//! its own and downloads in a few seconds, so there is no progress bar).

use windows::core::HSTRING;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_STYLE,
};

use super::release::{Release, Version};
use crate::i18n::{self, Texts};

/// What the person answered to an offered release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Install,
    Later,
    OpenPage,
}

/// The text of the question and what "Yes" means. A release without a checksum cannot be verified, so it is never
/// installed: the only thing offered is the page where it can be downloaded by hand.
fn question(texts: &Texts, release: &Release, current: Version) -> (String, Offer) {
    let head = (texts.update_available)(&release.version.to_string(), &current.to_string());
    if release.sha256.is_none() {
        (format!("{head}\n\n{}", texts.update_no_checksum), Offer::OpenPage)
    } else {
        (format!("{head}\n\n{}", texts.update_install_question), Offer::Install)
    }
}

/// Asks the person about `release` and waits for the answer.
pub fn offer(release: &Release, current: Version) -> Offer {
    let texts = i18n::current();
    let (text, on_yes) = question(texts, release, current);
    if show(&text, MB_YESNO) == IDYES.0 {
        on_yes
    } else {
        Offer::Later
    }
}

/// Shows a plain answer with one OK button and returns when it is closed.
pub fn show_message(message: &str) {
    show(message, MB_OK);
}

/// Always in front and focused: the process runs in the background, so a box that opens behind other windows would
/// look like nothing happened.
fn show(text: &str, buttons: MESSAGEBOX_STYLE) -> i32 {
    let text = HSTRING::from(text);
    let title = HSTRING::from(i18n::current().update_title);
    // SAFETY: the strings outlive the call; no owner window.
    unsafe { MessageBoxW(None, &text, &title, buttons | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST) }.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::release::DOWNLOAD_PREFIX;

    fn release(sha256: Option<[u8; 32]>) -> Release {
        Release {
            version: Version(0, 5, 0),
            url: format!("{DOWNLOAD_PREFIX}v0.5.0/ClaudeCodeArgbStatus-Setup-0.5.0.exe"),
            size: 10,
            sha256,
        }
    }

    #[test]
    fn a_verifiable_release_offers_to_install_and_names_both_versions() {
        for texts in [i18n::for_language(0x0409), i18n::for_language(0x0416)] {
            let (text, on_yes) = question(texts, &release(Some([1; 32])), Version(0, 4, 4));
            assert_eq!(on_yes, Offer::Install);
            assert!(text.contains("0.5.0") && text.contains("0.4.4"), "{text}");
            assert!(text.ends_with(texts.update_install_question), "{text}");
        }
    }

    #[test]
    fn a_release_without_checksum_only_offers_the_page() {
        for texts in [i18n::for_language(0x0409), i18n::for_language(0x0416)] {
            let (text, on_yes) = question(texts, &release(None), Version(0, 4, 4));
            assert_eq!(on_yes, Offer::OpenPage);
            assert!(text.ends_with(texts.update_no_checksum), "{text}");
        }
    }
}
