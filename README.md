# Claude Code ARGB Status

**English** · [Português](README.pt-BR.md)

A Windows tray app that shows what your [Claude Code](https://code.claude.com/docs) sessions are doing on the
ARGB lights of your PC case, through [SignalRGB](https://signalrgb.com/). It pulses orange when Claude needs you,
green when it finishes, blue when a step or a sub-agent is done, and gives the lights back to the effect you
chose in SignalRGB.

> Independent project, not affiliated with Anthropic, SignalRGB or COLORFUL. Made for **one setup**: the
> COLORFUL CVN B850M GAMING FROZEN V14A motherboard (USB `2F4C:1013`) with all its lights on positions 120 to
> 139 of the controller. For other hardware, adapt `signalrgb/ARGB_Status_Colorful.js` and the zones in
> `src/config.rs`.

## Install

1. Download `ClaudeCodeArgbStatus-Setup-<version>.exe` from the
   [latest release](https://github.com/medeiroz/claude-code-argb-status/releases/latest).
2. Run it. It does not ask for administrator rights.

The installer is not signed: if Windows shows the SmartScreen warning, click "More info" and then "Run anyway".

It copies the program, starts it with Windows, installs the SignalRGB plugin (restarting SignalRGB if the plugin
changed) and registers the Claude Code plugin with the `claude` command. If `claude` is not found, the plugin
files are still written and the command to run by hand is in `%USERPROFILE%\.argb-status\app.log`.

To update by hand, install the new version over the old one (the app can also do it, see
[Updates](#updates)). To remove it, use "Installed apps" in Windows; your settings stay in
`%USERPROFILE%\.argb-status`.

## Use

| When | Light | Lasts |
|---|---|---|
| A question, a plan to approve, a permission request or a form | orange pulses | 8 pulses (12 s); ends sooner when you answer |
| Claude finished | green pulses | 3 pulses (2.1 s) |
| Finished with a task still running in the background | green and blue pulses | 4 pulses (2.8 s) |
| A sub-agent, a task or a step of the task list finished | blue pulses | 3 pulses (2.1 s) |
| API error | red pulses | 5 pulses (3.5 s) |
| Usage limit | purple pulses | 5 pulses (7.5 s) |
| Summarising the conversation (`/compact`) | dark purple pulses | while it runs, at most 3 min |
| Claude is working (from your message until it stops) | the case goes dark and a cyan light runs round the fans | while it works, at most 1 h |

The alerts pulse and give the lights back. The running light is the one that stays: only while Claude works, and
every other effect shows over it. To go without it, delete its rule on the settings page.

The tray icon: click it to open the settings page (`http://127.0.0.1:17918/`); right-click for **Open settings**,
**Start with Windows**, the version in use and **Quit**. The version also shows in the icon's tooltip and next to
the title of the settings page. Quit stops the app; it comes back with the next Claude Code session or
message. To silence the lights for good, switch "Alerts on" off on the page.

In Claude Code, `/argb-status:config` helps you change the settings by asking.

### Effects and rules

You create **effects** (colour, one or two; pulse or blink; speed; how many times; where) and **rules** that say
which effect each moment lights: pick the hook, the tools (`mcp__server__*` takes a whole connector) or the kind,
and whether the effect repeats while the situation lasts. Besides pulsing and blinking, an effect can **run**: the
case takes the background colour you choose ("off" hides your own effect) and a light of the colour you choose runs
round the fans, with the speed of a lap, the length of its tail and the direction up to you. The order of the
effects is their priority. Settings are
saved in `%USERPROFILE%\.argb-status\config.json`, which only holds what differs from the defaults.

## Updates

Two boxes in the **Ajustes** tab of the settings page:

- **Check for updates** (on by default): about 5 minutes after the app opens, and then once a day, it asks
  GitHub for the latest release. When there is a newer version and the second box is unchecked, a dialog offers
  to install it; "No" asks again the next day.
- **Update automatically** (on by default, and only available while the first box is checked): no dialog. The
  app downloads the installer, installs it in the background and opens itself again; the tray icon disappears
  for a few seconds.

The tab also shows the installed version, with a **Check now** button that asks GitHub right away, whatever the
two boxes say. It always answers in a dialog and never installs without asking. A build made locally has no
version number to compare, so it checks nothing.

The installer is only run after its size and SHA-256 match what GitHub publishes for the release, and only if it
comes from this repository's releases. The installer is not signed (see above). A failed check tries again an
hour later, up to 3 times a day.

Your choices are in `%USERPROFILE%\.argb-status\update-options.json` and the time of the last check in
`update-state.json`; each step is written to `app.log` in the same folder.

If you are on 0.4.4 or earlier, install the next release by hand once; from then on the app updates itself.

## Footprint

Measured on the release build with the tray icon: about **2 MB of memory** (1.8 MB in Task Manager's Memory
column; 11 MB if you count the pages shared with Windows), no processor use while idle, 0.16 ms of processor per event, and a 60 MB tool result is read as a stream without
growing. Claude Code delivers its events straight to the program over HTTP; only the start of a session and each
message of yours run the `.exe` once, to start the app if it is not running. The lights' 40 ms clock exists only
while an effect plays.

## Privacy

Claude Code delivers each event whole, with the conversation's content, to the program on `127.0.0.1`. The program
uses the event name, the session, the folder, the tool name and a fingerprint of the call, and discards the rest
without writing it. `seen.json` keeps only the tool names and folders seen, to offer them as choices. If another
program takes port 17918 while this one is not running, that program would receive the events.

## How it works

```
Claude Code ── hooks ──► argb-status.exe (127.0.0.1:17918) ── UDP 17917 ──► SignalRGB plugin ──► LEDs
```

- `src/`: the program. `config`, `rules`, `engine` and `frame` are plain logic; `server` is the local service;
  `hookcmd` is the command hook; `setup` registers the plugins; `win/` is the tray, start with Windows and the
  single instance.
- `plugin/`: the Claude Code plugin (hooks, the settings command). `setup` writes it with the path of the `.exe`.
- `signalrgb/`: the plugin that paints the layer over the effect; without messages for half a second, the effect
  returns by itself. Only the SignalRGB must be open.
- `web/index.html`: the settings page, built into the `.exe`.

The hooks only observe: they never approve or deny anything.

## Build

Requires Rust on Windows.

```powershell
cargo test
cargo build --release
./installer/build.ps1            # installer; requires PowerShell 7 and Inno Setup 6
```

The SignalRGB plugin's test runs on Node: `node --test test/plugin-signalrgb.test.mjs`.

With the GNU toolchain (`x86_64-pc-windows-gnu`), if Rust cannot find the MinGW tools, point to them in
`.cargo/config.toml` (a local file, kept out of Git):

```toml
[target.x86_64-pc-windows-gnu]
rustflags = ["-Cdlltool=C:/path/to/mingw64/bin/dlltool.exe"]

[env]
WINDRES = "C:/path/to/mingw64/bin/windres.exe"
AR = "C:/path/to/mingw64/bin/ar.exe"
```

Without `windres`, the locally built `.exe` has no icon and no version information.

The icon is drawn in `src/icon.rs`; after changing it, run `cargo test write_app_icon -- --ignored` to update
`assets/app.ico`.

## Releasing

Every push to `main` that changes more than documentation publishes the release `v<major.minor>.<number>`, with
`major.minor` taken from `Cargo.toml` and the number increasing on its own. To go from 0.4 to 0.5, change the
version in `Cargo.toml`. There is no need to create tags by hand.

## License

[MIT](LICENSE). The controller's protocol was learned from the SignalRGB community plugin for Chinese
motherboards (nollie/chinese-motherboard); the plugin in this repository was written from scratch.
