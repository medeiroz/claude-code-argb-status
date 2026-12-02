//! The texts the program shows, in the language Windows is displayed in: Portuguese for any Portuguese,
//! English for everything else.

/// Every text in one language. A language missing one does not compile.
pub struct Texts {
    pub tooltip: &'static str,
    pub open_settings: &'static str,
    pub autostart: &'static str,
    pub version: &'static str,
    pub quit: &'static str,
    pub creating_tray_icon: &'static str,
    /// Title of every update message box.
    pub update_title: &'static str,
    /// "Version `new` is available (you have `current`)."
    pub update_available: fn(&str, &str) -> String,
    pub update_install_question: &'static str,
    /// Also asks whether to open the release page: without a checksum nothing is installed.
    pub update_no_checksum: &'static str,
    pub update_up_to_date: fn(&str) -> String,
    /// Followed by the reason.
    pub update_check_failed: &'static str,
    /// Followed by the reason.
    pub update_install_failed: &'static str,
    pub update_in_progress: &'static str,
}

const PT: Texts = Texts {
    tooltip: "Luzes do Claude Code",
    open_settings: "Abrir configuração",
    autostart: "Iniciar com o Windows",
    version: "Versão",
    quit: "Sair",
    creating_tray_icon: "não foi possível criar o ícone da bandeja",
    update_title: "Luzes do Claude Code",
    update_available: |new, current| format!("A versão {new} está disponível (você tem a {current})."),
    update_install_question: "Instalar agora?",
    update_no_checksum: "Esta versão não traz o hash para conferir o instalador, então não pode ser instalada automaticamente. Abrir a página da versão para baixar?",
    update_up_to_date: |version| format!("Você já tem a versão mais recente ({version})."),
    update_check_failed: "Não foi possível verificar as atualizações:",
    update_install_failed: "Não foi possível instalar a atualização:",
    update_in_progress: "Já existe uma verificação em andamento.",
};

const EN: Texts = Texts {
    tooltip: "Claude Code lights",
    open_settings: "Open settings",
    autostart: "Start with Windows",
    version: "Version",
    quit: "Quit",
    creating_tray_icon: "could not create the tray icon",
    update_title: "Claude Code lights",
    update_available: |new, current| format!("Version {new} is available (you have {current})."),
    update_install_question: "Install it now?",
    update_no_checksum: "This release has no checksum to verify the installer, so it cannot be installed automatically. Open the release page to download it?",
    update_up_to_date: |version| format!("You already have the latest version ({version})."),
    update_check_failed: "Could not check for updates:",
    update_install_failed: "Could not install the update:",
    update_in_progress: "An update check is already running.",
};

/// Portuguese when the language id says so (primary language 0x16), English otherwise.
pub fn for_language(id: u16) -> &'static Texts {
    if id & 0x3ff == 0x16 {
        &PT
    } else {
        &EN
    }
}

#[cfg(windows)]
pub fn current() -> &'static Texts {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    // SAFETY: no arguments; returns the language id by value.
    for_language(unsafe { GetUserDefaultUILanguage() })
}

#[cfg(not(windows))]
pub fn current() -> &'static Texts {
    &EN
}

/// The line that tells the version, as the menu and the icon's tooltip show it.
pub fn version_line(texts: &Texts, version: &str) -> String {
    format!("{} {version}", texts.version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_windows_display_language() {
        assert_eq!(for_language(0x0416).quit, "Sair"); // pt-BR
        assert_eq!(for_language(0x0816).quit, "Sair"); // pt-PT
        assert_eq!(for_language(0x0409).quit, "Quit"); // en-US
        assert_eq!(for_language(0x0407).quit, "Quit"); // de-DE
    }

    #[test]
    fn update_texts_are_filled_in_both_languages() {
        for id in [0x0409, 0x0416] {
            let t = for_language(id);
            for text in [
                t.update_title,
                t.update_install_question,
                t.update_no_checksum,
                t.update_check_failed,
                t.update_install_failed,
                t.update_in_progress,
            ] {
                assert!(!text.is_empty());
            }
            assert!((t.update_available)("0.5.0", "0.4.4").contains("0.5.0"));
            assert!((t.update_available)("0.5.0", "0.4.4").contains("0.4.4"));
            assert!((t.update_up_to_date)("0.4.4").contains("0.4.4"));
        }
    }

    #[test]
    fn tells_the_version_in_the_users_language() {
        assert_eq!(version_line(for_language(0x0416), "0.4.2"), "Versão 0.4.2");
        assert_eq!(version_line(for_language(0x0409), "0.4.2"), "Version 0.4.2");
    }
}
