//! Folders that Windows lets the user move, such as Documents (often under OneDrive).

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// The user's Documents folder, wherever it really is.
pub fn documents() -> Option<PathBuf> {
    // SAFETY: the returned string is copied and then freed once with the allocator that made it.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_documents_folder() {
        // Where it is is Windows' business (it may not even exist yet on a fresh runner); it must be a real path.
        let folder = super::documents().expect("Documents");
        assert!(folder.is_absolute(), "{folder:?}");
    }
}
