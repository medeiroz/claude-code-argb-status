//! `setup` and `unsetup`: put the program in its places, and take it out again. They register the Claude Code
//! plugin (hooks that call this very `.exe`) and the SignalRGB plugin that paints the lights.
//! The installer runs them after copying the files and before removing them.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::log::log;
use crate::settings::Settings;

/// The plugin's files; the program carries them so nothing else needs to be installed beside it.
const HOOKS: &str = include_str!("../plugin/hooks/hooks.json");
const PLUGIN: &str = include_str!("../plugin/.claude-plugin/plugin.json");
const MARKETPLACE: &str = include_str!("../.claude-plugin/marketplace.json");
const SKILL: &str = include_str!("../plugin/skills/config/SKILL.md");
const PLUGIN_README: &str = include_str!("../plugin/README.md");
const SIGNALRGB_PLUGIN: &str = include_str!("../signalrgb/ARGB_Status_Colorful.js");

const MARKETPLACE_NAME: &str = "argb-local";
const PLUGIN_ID: &str = "argb-status@argb-local";
const SIGNALRGB_FILE: &str = "ARGB_Status_Colorful.js";
/// The community plugin for the same controller: two plugins for one device fight over it.
const COMMUNITY_FILE: &str = "Colorful_Motherboard_Controller.js";

/// The version of this build: the release number when the release workflow gave one.
pub fn version() -> &'static str {
    option_env!("APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default().trim_matches('"').to_string()
}

/// The hooks file with the path of the `.exe` written in.
pub fn render_hooks(template: &str, exe: &Path) -> String {
    template.replace("{{EXE}}", &json_string(&exe.display().to_string()))
}

pub fn render_plugin_json(template: &str, version: &str) -> String {
    template.replace("{{VERSION}}", version)
}

/// Writes the marketplace that Claude Code installs the plugin from.
pub fn write_claude_plugin(dir: &Path, exe: &Path) -> io::Result<()> {
    let files = [
        (".claude-plugin/marketplace.json", MARKETPLACE.to_string()),
        ("plugin/.claude-plugin/plugin.json", render_plugin_json(PLUGIN, version())),
        ("plugin/hooks/hooks.json", render_hooks(HOOKS, exe)),
        ("plugin/skills/config/SKILL.md", SKILL.to_string()),
        ("plugin/README.md", PLUGIN_README.to_string()),
    ];
    for (path, text) in files {
        let target = dir.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, text)?;
    }
    Ok(())
}

/// Puts the SignalRGB plugin in `plugins`, keeping a copy of the community plugin it replaces. True when
/// something changed (SignalRGB has to restart to notice).
pub fn install_signalrgb_plugin(plugins: &Path, backup: &Path, source: &str) -> io::Result<bool> {
    let mut changed = false;
    let community = plugins.join(COMMUNITY_FILE);
    if community.exists() {
        std::fs::create_dir_all(backup)?;
        let saved = backup.join(COMMUNITY_FILE);
        // Never over a copy already kept: that one is the original.
        if !saved.exists() {
            std::fs::copy(&community, &saved)?;
        }
        std::fs::remove_file(&community)?;
        changed = true;
    }
    let ours = plugins.join(SIGNALRGB_FILE);
    // Line endings are not a change: SignalRGB restarts to load a plugin, and builds made on different
    // systems carry the same file with different endings.
    let plain = |text: &str| text.replace("\r\n", "\n");
    if std::fs::read_to_string(&ours).ok().map(|t| plain(&t)) != Some(plain(source)) {
        std::fs::write(&ours, source)?;
        changed = true;
    }
    Ok(changed)
}

/// Takes the SignalRGB plugin out and puts the community one back, if there was one. True when something changed.
pub fn remove_signalrgb_plugin(plugins: &Path, backup: &Path) -> io::Result<bool> {
    let mut changed = false;
    let ours = plugins.join(SIGNALRGB_FILE);
    if ours.exists() {
        std::fs::remove_file(ours)?;
        changed = true;
    }
    let saved = backup.join(COMMUNITY_FILE);
    if saved.exists() && !plugins.join(COMMUNITY_FILE).exists() {
        std::fs::copy(saved, plugins.join(COMMUNITY_FILE))?;
        changed = true;
    }
    Ok(changed)
}

/// Runs a command without a console window and returns whether it succeeded, with its output.
fn run_hidden(program: &Path, args: &[&str]) -> (bool, String) {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match command.output() {
        Ok(out) => (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim().to_string()),
        Err(e) => (false, e.to_string()),
    }
}

/// The `claude` command, on the PATH or where its installer puts it.
fn find_claude() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>());
    let home = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".local").join("bin"));
    on_path
        .chain(home)
        .flat_map(|dir| ["claude.exe", "claude.cmd", "claude"].map(|name| dir.join(name)))
        .find(|candidate| candidate.is_file())
}

/// Stops SignalRGB and starts it again, so it loads (or forgets) the plugin. Only when its launcher exists.
fn restart_signalrgb() {
    let Some(launcher) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("VortxEngine").join("SignalRgbLauncher.exe")).filter(|p| p.is_file()) else {
        return;
    };
    let taskkill = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("taskkill.exe");
    run_hidden(&taskkill, &["/F", "/IM", "SignalRgb.exe", "/IM", "SignalRgbLauncher.exe"]);
    std::thread::sleep(Duration::from_secs(2));
    let mut command = Command::new(launcher);
    command.arg("--silent").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let _ = command.spawn();
}

#[cfg(windows)]
fn signalrgb_plugins() -> Option<PathBuf> {
    crate::win::known::documents().map(|d| d.join("WhirlwindFX").join("Plugins")).filter(|p| p.is_dir())
}

#[cfg(not(windows))]
fn signalrgb_plugins() -> Option<PathBuf> {
    None
}

/// `ARGB_STATUS_SETUP_DRY` set: write the files in the data folder and touch nothing else.
fn dry_run() -> bool {
    std::env::var_os("ARGB_STATUS_SETUP_DRY").is_some()
}

fn claude_dir(settings: &Settings) -> PathBuf {
    settings.home.join("claude")
}

/// Registers both plugins. Anything that cannot be done is logged and the rest goes on: an installer must not
/// fail because SignalRGB or Claude Code is not on the machine yet.
pub fn run_setup() {
    let settings = Settings::from_env();
    let say = |line: &str| log(&settings.home, &format!("setup: {line}"));
    let Ok(exe) = std::env::current_exe() else { return say("cannot find the program's own path") };

    let dir = claude_dir(&settings);
    match write_claude_plugin(&dir, &exe) {
        Err(e) => say(&format!("could not write the Claude Code plugin: {e}")),
        // The installer's test only checks the files, and must not touch the machine's own Claude Code.
        Ok(()) if dry_run() => say("dry run: plugins not registered"),
        Ok(()) => match find_claude() {
            None => say(&format!("the claude command was not found; later run: claude plugin marketplace add \"{}\" and claude plugin install {PLUGIN_ID}", dir.display())),
            Some(claude) => {
                // The same name may point at an older folder: start over.
                run_hidden(&claude, &["plugin", "marketplace", "remove", MARKETPLACE_NAME]);
                for args in [vec!["plugin", "marketplace", "add", dir.to_str().unwrap_or_default()], vec!["plugin", "install", PLUGIN_ID]] {
                    let (ok, output) = run_hidden(&claude, &args);
                    say(&format!("claude {}: {}", args[..2].join(" "), if ok { "ok".into() } else { format!("failed: {output}") }));
                }
            }
        },
    }

    if dry_run() {
        return;
    }
    match signalrgb_plugins() {
        None => say("SignalRGB's plugin folder was not found; the lights need its plugin"),
        Some(plugins) => match install_signalrgb_plugin(&plugins, &settings.home.join("backup"), SIGNALRGB_PLUGIN) {
            Err(e) => say(&format!("could not install the SignalRGB plugin: {e}")),
            Ok(changed) => {
                say(&format!("SignalRGB plugin {}", if changed { "installed" } else { "already in place" }));
                if changed {
                    restart_signalrgb();
                }
            }
        },
    }
}

/// Takes the registrations out; the data folder (settings, backups) stays.
pub fn run_unsetup() {
    let settings = Settings::from_env();
    let say = |line: &str| log(&settings.home, &format!("unsetup: {line}"));
    if dry_run() {
        let _ = std::fs::remove_dir_all(claude_dir(&settings));
        return;
    }
    if let Some(claude) = find_claude() {
        run_hidden(&claude, &["plugin", "uninstall", PLUGIN_ID]);
        run_hidden(&claude, &["plugin", "marketplace", "remove", MARKETPLACE_NAME]);
        say("Claude Code plugin removed");
    }
    let _ = std::fs::remove_dir_all(claude_dir(&settings));
    if let Some(plugins) = signalrgb_plugins() {
        match remove_signalrgb_plugin(&plugins, &settings.home.join("backup")) {
            Ok(true) => restart_signalrgb(),
            Ok(false) => {}
            Err(e) => say(&format!("could not remove the SignalRGB plugin: {e}")),
        }
    }
}
