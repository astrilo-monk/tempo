# Tempo

A personal desktop app for Windows and Linux, written in Rust. It has a clock, timers, a Pomodoro, and a stopwatch, and it keeps a history of what you did so you can see where your time goes.

Everything stays on your computer and Tempo works fully offline. The only time it uses the network is the update check, which is off until you ask for it.

## Install

Download from the [Releases](../../releases) page. Each release has:

| File                              | For                                                                |
| --------------------------------- | ------------------------------------------------------------------ |
| `Tempo-Setup-<version>.exe`       | **Windows, recommended.** A normal installer with a Start menu entry. |
| `tempo.exe`                       | Windows, no install. Run it from anywhere.                          |
| `tempo_<version>-1_amd64.deb`     | Debian, Ubuntu and similar.                                         |
| `Tempo-<version>-x86_64.AppImage` | Any other Linux. Nothing to install.                                |
| `SHA256SUMS.txt`                  | Checksums, if you want to verify a download.                        |

Windows may warn about an unknown publisher because the files aren't code-signed: choose **More info**, then **Run anyway**.

- **Windows installer:** installs just for you (no administrator password) into `%LOCALAPPDATA%\Programs\Tempo`, adds a Start menu entry and optionally a desktop shortcut.
- **Debian and Ubuntu:** `sudo apt install ./tempo_<version>-1_amd64.deb`. Tempo then appears in your app menu.
- **AppImage:** `chmod +x Tempo-*.AppImage`, then double-click it or run `./Tempo-*.AppImage`. It uses the system's OpenGL and xkbcommon libraries, which desktop Linux already has.

Want to build it yourself? See [Build from source](#build-and-run-on-windows).

## Updating and uninstalling

**Updating.** Tempo never updates itself. Settings, About shows your version and has a **Check for updates** button that asks GitHub for the newest release and links you to it. An automatic weekly check is available but off until you tick it. To update, quit Tempo (right-click its tray icon, Quit), then install the new version over the old one: run the new installer on Windows, `apt install` the new `.deb` on Debian, or replace the AppImage file. Your history and settings are kept. [CHANGELOG.md](CHANGELOG.md) lists what changed and any upgrade notes.

**Uninstalling.**

- **Windows:** Settings, Apps, Installed apps, Tempo, Uninstall. This removes the program, its shortcuts and the "start with Windows" entry. It then asks whether to delete your history too, and the default answer is **No**.
- **Debian and Ubuntu:** `sudo apt remove tempo`.
- **AppImage:** delete the file.

Your history is never deleted silently. It stays in the data folder (see [Where your data lives](#where-your-data-lives)) until you remove it yourself.

## Features

- **Clock**: local time with 12h/24h toggle and world clocks (any IANA zone, e.g. `Asia/Kolkata`).
- **Timer**: presets (5 min, 10 min, 25 min, 1 hour) and a **+** button that opens a popup to set hours, minutes, seconds and a name. Several timers can run at once.
- **Pomodoro**: write what you're working on, then start. Focus, short break and long break lengths are editable right on the screen (with presets), phases can auto-advance, and recent tasks are one click away. Session dots fill as you go.
- **Stopwatch**: laps with best and worst highlighted, optional label, save to history.
- **Stats**: time today and over 7 or 30 days, sessions, daily average, streak, daily chart, time per task (for example, how long you spent on Compiler Design), full history, CSV export.
- A banner and taskbar attention request when a timer or Pomodoro phase ends, plus a sound you can choose in Settings (Chime, Bell, Soft, Digital, Classic beeps, or your own sounds) with a volume control and a Preview button. Use "Add sound..." in Settings to pick a WAV, MP3, WMA, M4A, OGG or FLAC file (up to 5 MB); Tempo keeps a copy in its sounds folder, so it still works if the original moves. "Remove" deletes only that copy. On Windows the sound plays through the system audio; on Linux it needs `paplay`, `pw-play` or `aplay` installed. Timers keep running while the window is minimised.
- The window title shows the live countdown (for example `24:31 · Focus - Compiler Design - Tempo`), and a green dot in the sidebar marks anything that is running.
- Closing the app mid-session keeps the session; next time you open Tempo you choose what to do with it.
- Keyboard shortcuts: `Ctrl+1` to `Ctrl+6` switch screens, `Space` starts or pauses the Pomodoro or stopwatch, `L` takes a lap, `V` turns the sound ripples on or off.
- **Sound ripples** (Windows): an optional background that follows the music playing on your PC. The shape follows the sound's spectrum (low notes at the bottom, high notes at the top), bass sets its size and loudness how bright it is. Switch it on or off from the sidebar (or press `V`).
  - **Styles:** Glow and Lines (a wave with rings on the beat, wrapped around the Pomodoro ring), Circle (bars around a circle), Compact (a small strip of bars under the clock and timers), Ambient (slow pools of colour behind two flowing rings) and ASCII (ring or columns, four character sets, adjustable text size).
  - **Colours:** four built-in pairs, or make your own. A colour too close to the background is drawn lighter or darker so it stays visible.
  - **Profiles:** Everyday, Focus, Party and Terminal are built in, and you can save your own. A profile keeps the style, colours, strength and ASCII options, not the audio source.
- **Choose what the ripples follow**: all sound from the Windows default output or one you pick, or only the apps you tick on the Ripples screen (Spotify, ytm-rs, a browser and so on). If two ticked apps are playing, the one that started most recently wins. Tempo shows what it is following, says when a chosen app isn't open or a device is missing, and reconnects when devices change. It listens only while switched on and records nothing.
  - Following single apps needs Windows 10 version 2004 or newer.
  - A browser counts as one app, so all of its tabs are heard.
  - A paused app and a muted app can't be told apart: both are silent.
- **Performance**: choose Smooth (up to 60 frames a second), Balanced (30) or Saver (about 15, less detail). While the window is minimised, or the Compact strip isn't on the current screen, Tempo stops analysing sound and animating.
- **Runs in the background** (Windows): closing the window hides Tempo in the system tray instead of quitting, so timers keep running. Click the tray icon to bring it back; right-click for Show, Pause/Resume, Mini timer and Quit. The tooltip shows what is running. Turn this off in Settings, Desktop. Where there is no tray (Linux), closing the window asks before quitting something that is running.
- **Global shortcuts**: start, pause, resume and reset from any app, even while Tempo is hidden. Change them in Settings, Desktop.
- **Desktop notifications** when a timer or Pomodoro phase ends and Tempo isn't in front of you.
- **Mini timer**: a small floating window with the remaining time, your task, and Pause/Resume and Cancel. Keep it above other windows, or hide it again with its x.
- **Start with Windows**: optional, off by default, in Settings, Desktop. Can start hidden in the tray.
- **Session outcomes**: a focus session ends as completed, cancelled, interrupted (with an optional reason) or abandoned. Add a note about what you got done, and search tasks, notes and reasons in Stats.
- **Daily focus target and day review**: set your own target (none by default) and look back at any day: total focus time, outcomes, time per task and a timeline.
- **Routines**: your own focus and break sequences, such as 50/10 three times, saved and run from the Pomodoro screen.
- **Session recovery**: if Tempo is closed, crashes or the computer sleeps or restarts during a session, you choose whether to resume it, save it, correct the time or discard it. Time away is never counted by itself. This covers Pomodoro sessions and routines, not the Timer or Stopwatch.
- Light on resources: it only redraws when something on screen changes, so a running timer uses almost no CPU.

## Background, shortcuts and the mini timer

| Shortcut (default) | What it does                                                                 |
| ------------------ | ---------------------------------------------------------------------------- |
| `Ctrl+Alt+P`       | Start, pause or resume whatever is running                                   |
| `Ctrl+Alt+R`       | Cancel the running Pomodoro session (saved as cancelled) or reset the running timer; the stopwatch just pauses and keeps its time |
| `Ctrl+Alt+T`       | Show or hide the Tempo window                                                |
| `Ctrl+Alt+M`       | Show or hide the mini timer                                                  |

- Change any of them in Settings, Desktop: click the shortcut, then press the new keys. A shortcut needs at least two of Ctrl, Alt and Shift, so it can't clash with typing or common Windows shortcuts. If another app already owns a combination, Settings says so next to it.
- "Whatever is running" means a running Pomodoro first, then the timer that finishes first, then the stopwatch.
- Starting a focus session with a shortcut still needs a task name: if there isn't one, Tempo opens on the Pomodoro screen and asks for it.
- Notifications appear only when Tempo is hidden, minimised or behind other windows. They go through Windows' own notification system, so Focus Assist and your notification settings apply. On Linux they use `notify-send` if it is installed.
- **Start with Windows** adds a per-user entry (no admin needed). Remove it any time by unticking the box, or in Task Manager's Startup tab. It starts Tempo with `--background`, which keeps the window hidden in the tray.
- The mini timer remembers where you put it until you quit. Drag it from anywhere that isn't a button.

## Where your data lives

Everything stays on your computer in a single SQLite file. Settings has a Storage section that shows its size, opens the folder, and can delete your history.

| System  | Location                          |
| ------- | --------------------------------- |
| Windows | `%LOCALAPPDATA%\Tempo\tempo.db`   |
| Linux   | `~/.local/share/Tempo/tempo.db`   |

CSV exports go to your Documents folder.

## Build and run on Windows

You need [Rust](https://rustup.rs) with the MSVC toolchain. The installer will ask for the Visual Studio Build Tools ("Desktop development with C++"), which are needed to compile SQLite.

```
cargo build --release
```

The result is a single `target\release\tempo.exe`. Double-click it, or copy it somewhere permanent and pin it to Start or the taskbar. You can also run `cargo install --path .` and launch it with `tempo` from any terminal.

Windows SmartScreen may warn about an unknown publisher because the exe isn't code-signed. Choose **More info**, then **Run anyway**.

## Build and run on Linux

Install Rust from [rustup.rs](https://rustup.rs) and a C toolchain plus the usual windowing libraries.

Debian and Ubuntu:

```
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev
```

Fedora:

```
sudo dnf install gcc pkgconf libxkbcommon-devel wayland-devel libX11-devel mesa-libGL-devel
```

Then:

```
cargo build --release
./target/release/tempo
```

To add it to your app menu:

```
mkdir -p ~/.local/bin ~/.local/share/applications
cp target/release/tempo ~/.local/bin/tempo
cat > ~/.local/share/applications/tempo.desktop <<'EOF'
[Desktop Entry]
Name=Tempo
Exec=tempo
Type=Application
Categories=Utility;Clock;
EOF
```

Make sure `~/.local/bin` is on your `PATH`, or use the full path in `Exec=`.

Differences on Linux: no completion sound (the chime is Windows-only), and whether the taskbar entry flashes depends on your desktop environment. Desktop notifications need `notify-send` (package `libnotify-bin`) and update checks need `curl`; the `.deb` recommends both.

## Graphics backend

Tempo uses the OpenGL renderer, which keeps memory and file size low. If it doesn't open on an unusual graphics setup (some virtual machines or remote desktops), build with the other renderer instead:

```
cargo build --release --no-default-features --features wgpu
```

## Tests

```
cargo test
```

## Measuring performance

With Tempo running and music playing, this reports its CPU and memory use:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\measure.ps1 -Seconds 120
```

## Releasing a version

1. Set the new `version` in `Cargo.toml`.
2. Add a `## <version>` section to `CHANGELOG.md`, with upgrade notes if anything needs them. The release notes are taken from it.
3. Commit, then tag and push:

```
git tag v0.4.0
git push origin v0.4.0
```

GitHub builds everything a few minutes later and attaches it to a new Release: the Windows installer and `tempo.exe`, the `.deb`, the AppImage and the checksums. The release stops with an error if the tag doesn't match the version in `Cargo.toml` or the changelog section is missing.

To build the packages yourself, run `cargo build --release` first, then:

- `.deb`: `cargo install cargo-deb`, then `cargo deb --no-build`.
- AppImage: `packaging/linux/build-appimage.sh` (needs [appimagetool](https://github.com/AppImage/appimagetool)).
- Windows installer: `iscc /DAppVersion=<version> packaging\windows\tempo.iss` (needs [Inno Setup](https://jrsoftware.org/isinfo.php)).
