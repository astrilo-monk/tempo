# Tempo

A personal desktop app for Windows and Linux, written in Rust. A clock, timers, a Pomodoro and a stopwatch, with a history of what you did so you can see where your time goes.

Everything stays on your computer. There is no account, and Tempo works fully offline. The only time it uses the network is the update check, which is off until you ask for it.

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

Want to build it yourself? See [Build from source](#build-from-source).

## Updating and uninstalling

**Updating.** Tempo never updates itself. Settings, About shows your version and has a **Check for updates** button that asks GitHub for the newest release and links you to it. An automatic weekly check is available but off until you tick it. To update, quit Tempo (right-click its tray icon, Quit), then install the new version over the old one: run the new installer on Windows, `apt install` the new `.deb` on Debian, or replace the AppImage file. Your history and settings are kept. [CHANGELOG.md](CHANGELOG.md) lists what changed and any upgrade notes.

**Uninstalling.**

- **Windows:** Settings, Apps, Installed apps, Tempo, Uninstall. This removes the program, its shortcuts and the "start with Windows" entry. It then asks whether to delete your history too, and the default answer is **No**.
- **Debian and Ubuntu:** `sudo apt remove tempo`.
- **AppImage:** delete the file.

Your history is never deleted silently. It stays in the data folder (see [Where your data lives](#where-your-data-lives)) until you remove it yourself.

## The four tools

| Tool          | What it does                                                                                              |
| ------------- | --------------------------------------------------------------------------------------------------------- |
| **Clock**     | Local time with a 12h/24h toggle, plus world clocks for any IANA zone (for example `Asia/Kolkata`).        |
| **Timer**     | Presets (5 min, 10 min, 25 min, 1 hour) and a **+** button for a custom length and name. Run several at once. |
| **Pomodoro**  | Write what you're working on, then start. Edit focus and break lengths on the screen, with presets.        |
| **Stopwatch** | Laps with the best and worst highlighted, an optional label, and save to history.                          |

A green dot in the sidebar marks anything that is running, and the window title shows the live countdown, for example `24:31 · Focus - Compiler Design - Tempo`.

## Pomodoro in more detail

- **Outcomes:** a focus session ends as completed, cancelled, interrupted (with an optional reason) or abandoned. Add a note about what you got done.
- **Routines:** your own sequences, such as 50/10 three times. Save them and run them from the Pomodoro screen.
- **Recovery:** if Tempo is closed, crashes, or the computer sleeps or restarts mid-session, you choose to resume it, save it, correct the time, or discard it. Time away is never counted by itself. This covers Pomodoro sessions and routines, not the Timer or Stopwatch.
- **Auto-advance** between phases, and your recent tasks one click away.

## Stats

- Time today and over 7 or 30 days, sessions, daily average and streak.
- Daily chart and time per task (for example, how long you spent on Compiler Design).
- Search tasks, notes and interruption reasons. Full history and CSV export.
- An optional **daily focus target** (none by default) and a **day review**: total focus time, outcomes, time per task and a timeline for any day.

## Running in the background

Tempo can stay out of the way and keep your timers running.

- **System tray** (Windows): closing the window hides Tempo in the tray instead of quitting. Click the icon to bring it back. Right-click for Show, Pause/Resume, Mini timer and Quit. The tooltip shows what is running. Where there is no tray (Linux), closing the window asks before quitting something that is running.
- **Global shortcuts:** control timers from any app, even while Tempo is hidden.
- **Desktop notifications** when a timer or Pomodoro phase ends and Tempo isn't in front of you.
- **Mini timer:** a small floating window with the remaining time, your task, and Pause/Resume and Cancel.
- **Start with Windows:** optional, off by default, and can start hidden in the tray.

All of these are in **Settings, Desktop**.

### Global shortcuts

| Default shortcut | What it does                                    |
| ---------------- | ----------------------------------------------- |
| `Ctrl+Alt+P`     | Start, pause or resume whatever is running      |
| `Ctrl+Alt+R`     | Cancel the running session or reset the running timer |
| `Ctrl+Alt+T`     | Show or hide the Tempo window                   |
| `Ctrl+Alt+M`     | Show or hide the mini timer                     |

How they behave:

- **Which tool counts as "running":** a running Pomodoro first, then the timer that finishes first, then the stopwatch.
- **Cancel:** a Pomodoro session is saved as cancelled. A timer goes back to its full length. The stopwatch just pauses and keeps its time.
- **Task name:** starting a focus session needs one. If there isn't one, Tempo opens on the Pomodoro screen and asks for it.
- **Changing a shortcut:** click it in Settings, then press the new keys. It needs at least two of Ctrl, Alt and Shift, so it can't clash with typing or common Windows shortcuts. If another app already owns a combination, Settings says so.

### Notifications, startup and the mini timer

- Notifications appear only when Tempo is hidden, minimised or behind other windows. They use Windows' own notification system, so Focus Assist and your notification settings apply. On Linux they use `notify-send` if it is installed.
- **Start with Windows** adds a per-user entry (no admin needed). Untick the box to remove it, or use Task Manager's Startup tab. It launches Tempo with `--background`, which keeps the window hidden in the tray.
- The mini timer remembers where you put it until you quit. Drag it from anywhere that isn't a button. You can keep it above other windows or not.

## Alerts and sounds

- A banner and a taskbar attention request when a timer or Pomodoro phase ends.
- Pick a sound in Settings: Chime, Bell, Soft, Digital, Classic beeps, or your own. There is a volume control and a Preview button.
- **Add your own:** use "Add sound..." to pick a WAV, MP3, WMA, M4A, OGG or FLAC file (up to 5 MB). Tempo keeps a copy in its sounds folder, so it still works if the original moves. "Remove" deletes only that copy.
- On Windows the sound plays through the system audio. On Linux it needs `paplay`, `pw-play` or `aplay`.

## Sound ripples (Windows)

An optional background that follows the music playing on your PC, like a drop in water.

- **What moves:** the outline follows the sound's spectrum (low notes at the bottom, high notes at the top). Bass sets its size, loudness sets its brightness, and strong beats send rings outwards. On the Pomodoro screen it wraps around the timer ring.
- **Look:** a soft glow, lines or ASCII characters, in one of four colour pairs (Plasma, Acid, Glacier, Ultraviolet), with a boldness setting.
- **Switch it** on or off from the sidebar, or press `V`.
- **Choose what it follows:** all sound, or only the apps you tick on the Ripples screen (Spotify, ytm-rs, a browser and so on). If two ticked apps are playing, the one that started most recently wins. A browser counts as one app, so all of its tabs are heard.
- Following single apps needs Windows 10 version 2004 or newer. It listens only while switched on and records nothing.

## Keyboard shortcuts inside the app

| Keys              | Action                                         |
| ----------------- | ---------------------------------------------- |
| `Ctrl+1` to `Ctrl+6` | Switch screens                              |
| `Space`           | Start or pause the Pomodoro or stopwatch       |
| `L`               | Take a lap                                     |
| `V`               | Turn the sound ripples on or off               |

## Where your data lives

Everything is in a single SQLite file, outside the program's folder, so installing, updating and uninstalling never touch it. Settings has a Storage section that shows its size, opens the folder, and can delete your history. CSV exports go to your Documents folder.

| System  | Location                        |
| ------- | ------------------------------- |
| Windows | `%LOCALAPPDATA%\Tempo\tempo.db` |
| Linux   | `~/.local/share/Tempo/tempo.db` |

Tempo is light on resources: it only redraws when something on screen changes, so a running timer uses almost no CPU.

## Build from source

### Windows

You need [Rust](https://rustup.rs) with the MSVC toolchain. The installer will ask for the Visual Studio Build Tools ("Desktop development with C++"), which are needed to compile SQLite.

```
cargo build --release
```

The result is a single `target\release\tempo.exe`. Double-click it, or copy it somewhere permanent and pin it to Start or the taskbar. You can also run `cargo install --path .` and launch it with `tempo` from any terminal.

### Linux

Install Rust from [rustup.rs](https://rustup.rs), then a C toolchain and the windowing libraries.

Debian and Ubuntu:

```
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev
```

Fedora:

```
sudo dnf install gcc pkgconf libxkbcommon-devel wayland-devel libX11-devel mesa-libGL-devel
```

Then build and run:

```
cargo build --release
./target/release/tempo
```

To add it to your app menu:

```
mkdir -p ~/.local/bin ~/.local/share/applications
cp target/release/tempo ~/.local/bin/tempo
cat > ~/.local/share/applications/tempo.desktop <<'DESKTOP'
[Desktop Entry]
Name=Tempo
Exec=tempo
Type=Application
Categories=Utility;Clock;
DESKTOP
```

Make sure `~/.local/bin` is on your `PATH`, or use the full path in `Exec=`.

Differences on Linux: no completion sound (the chime is Windows-only), no system tray, and whether the taskbar entry flashes depends on your desktop environment. Desktop notifications need `notify-send` (package `libnotify-bin`) and update checks need `curl`; the `.deb` recommends both.

### Graphics backend

Tempo uses the OpenGL renderer, which keeps memory and file size low. If it doesn't open on an unusual graphics setup (some virtual machines or remote desktops), build with the other renderer:

```
cargo build --release --no-default-features --features wgpu
```

### Tests

```
cargo test
```

## Releasing a version

1. Set the new `version` in `Cargo.toml`.
2. Add a `## <version>` section to `CHANGELOG.md`, with upgrade notes if anything needs them. The release notes are taken from it.
3. Commit, then tag and push:

```
git tag v0.3.0
git push origin v0.3.0
```

GitHub builds everything a few minutes later and attaches it to a new Release: the Windows installer and `tempo.exe`, the `.deb`, the AppImage and the checksums. The release stops with an error if the tag doesn't match the version in `Cargo.toml` or the changelog section is missing.

To build the packages yourself, run `cargo build --release` first, then:

- `.deb`: `cargo install cargo-deb`, then `cargo deb --no-build`.
- AppImage: `packaging/linux/build-appimage.sh` (needs [appimagetool](https://github.com/AppImage/appimagetool)).
- Windows installer: `iscc /DAppVersion=<version> packaging\windows\tempo.iss` (needs [Inno Setup](https://jrsoftware.org/isinfo.php)).
