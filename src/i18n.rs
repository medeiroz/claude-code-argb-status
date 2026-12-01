//! The texts the program shows, in the language Windows is displayed in: Portuguese for any Portuguese,
//! English for everything else.

/// Every text in one language. A language missing one does not compile.
pub struct Texts {
    pub tooltip: &'static str,
    pub open_settings: &'static str,
    pub autostart: &'static str,
    pub quit: &'static str,
    pub creating_tray_icon: &'static str,
}

const PT: Texts = Texts {
    tooltip: "Luzes do Claude Code",
    open_settings: "Abrir configuração",
    autostart: "Iniciar com o Windows",
    quit: "Sair",
    creating_tray_icon: "não foi possível criar o ícone da bandeja",
};

const EN: Texts = Texts {
    tooltip: "Claude Code lights",
    open_settings: "Open settings",
    autostart: "Start with Windows",
    quit: "Quit",
    creating_tray_icon: "could not create the tray icon",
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
}
