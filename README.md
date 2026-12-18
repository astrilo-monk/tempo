# Tempo

**A fast, tiny, offline focus app for Windows and Linux.** Clock, timers, Pomodoro and stopwatch in one small native window, with a history of where your time went and an optional music-reactive background.

No account. No internet needed. No browser tab left open eating memory.

---

## Why Tempo

Most Pomodoro and timer tools run inside a browser or a bundled web engine. That works, but a web page needs a whole browser behind it. Tempo is a single native program written in Rust, so it uses a small fraction of the memory.

Measured on the author's Windows PC with `scripts\measure.ps1`:

| Situation                                    | Memory               | CPU        |
| -------------------------------------------- | -------------------- | ---------- |
| Idle, clock running, no music (no ripples)   | about **7 MB**       | 0 to 2%    |
| Sound ripples on, music playing              | peaks near 23 MB briefly, then settles **under 11 MB** | 0 to 2%    |

How that compares with the usual alternatives (typical figures, not measurements of any one product):

| | **Tempo** | Pomodoro website in a Chrome tab | Desktop app built on a bundled browser (Electron) |
| --- | --- | --- | --- |
| Memory | **7 to 11 MB** | Often 100 MB or more for the tab alone; Chrome as a whole easily passes 1 GB with a few tabs open | Commonly 150 MB or more, even when idle |
| Needs a browser open | No | Yes | No |
| Needs internet | **No** | Usually | Often |
| Needs an account | **No** | Often | Often |
| Keeps running in the tray | Yes | No, the tab must stay open | Sometimes |
| Your data | **A file on your PC** | On the site's servers | Varies |

What that means day to day:

- **Light.** It redraws only when something on screen changes, so a running timer costs almost no CPU. When the window is minimised or in the tray, the visualizer stops completely.
- **Quick to open.** One small executable, with no runtime or browser to start first.
- **Private.** Your history lives in one SQLite file on your computer. The only network use is the update check, which is off until you turn it on.
- **Reliable.** Close the window and your timers keep going in the tray. If Tempo crashes or the PC sleeps mid-session, it asks what you want to do with the session instead of guessing.
- **Yours to control.** Global shortcuts, a floating mini timer, your own sounds, routines and colours.

---

## Features

### Time tools
- **Clock:** local time with a 12h/24h toggle, plus world clocks for any time zone (for example `Asia/Kolkata`).
- **Timer:** presets (5 min, 10 min, 25 min, 1 hour) and a **+** button for a custom time and name. Several timers can run at once.
- **Pomodoro:** write what you're working on, then start. Focus, short break and long break lengths are editable on the screen, phases can auto-advance, recent tasks are one click away, and session dots fill as you go.
- **Stopwatch:** laps with best and worst highlighted, an optional label, and save to history.
- **Routines:** your own focus and break sequences, such as 50 minutes of focus and 10 of rest, three times. Save and run them from the Pomodoro screen.

### Understanding your time
- **Stats:** time today and over 7 or 30 days, sessions, daily average, streak, a daily chart, time per task, full history and CSV export.
- **Session outcomes:** a focus session ends as completed, cancelled, interrupted (with an optional reason) or abandoned. Add a note about what you got done, and search tasks, notes and reasons.
- **Daily focus target and day review:** set your own target (none by default) and look back at any day: total focus time, outcomes, time per task and a timeline.
- **Session recovery:** if Tempo closes, crashes, or the computer sleeps or restarts mid-session, you choose to resume, save, correct the time or discard it. Time away is never counted automatically. This covers Pomodoro sessions and routines.

### Living on your desktop
- **Runs in the background:** closing the window hides Tempo in the system tray so timers keep running. The tray menu has Show, Pause/Resume, Mini timer and Quit, and the tooltip shows what is running. On Linux, where there is no tray, closing asks before quitting something that is running.
- **Global shortcuts:** start, pause, resume and reset from any app, even while Tempo is hidden. You can change them in Settings.
- **Mini timer:** a small floating window with the time left, your task, and Pause/Resume and Cancel. Keep it above other windows or hide it again.
- **Desktop notifications** when a timer or Pomodoro phase ends and Tempo isn't in front of you.
- **Start with Windows:** optional, off by default, and it can start hidden in the tray.
- **Sounds:** Chime, Bell, Soft, Digital or Classic beeps, or add your own (WAV, MP3, WMA, M4A, OGG or FLAC up to 5 MB). Volume control and a Preview button.
- **Live title:** the window title shows the countdown, for example `24:31 · Focus - Compiler Design - Tempo`, and a green sidebar dot marks anything running.
- **Light and dark themes.**
- **Keyboard shortcuts:** `Ctrl+1` to `Ctrl+6` switch screens, `Space` starts or pauses, `L` takes a lap, `V` toggles the ripples.

### Sound ripples (Windows)
An optional background that reacts to the music playing on your PC. Low notes sit at the bottom and high notes at the top, bass sets the size and loudness sets the brightness. Switch it on from the sidebar, or press `V`.

- **Styles:** Glow, Lines, Circle, Compact (a small strip under the clock and timers), Ambient (slow soft colour) and ASCII (four character sets, adjustable size).
- **Colours and profiles:** four built-in colour pairs or your own, and profiles (Everyday, Focus, Party, Terminal, or ones you save). Colours too close to the background are adjusted so they stay visible.
- **Follow only what you choose:** all sound from the default output, a specific output device, or just the apps you tick (Spotify, ytm-rs, a browser and so on). Tempo shows what it is following, says when an app or device is missing, and reconnects on its own. It listens only while switched on and records nothing.
- **Performance modes:** Smooth (up to 60 frames a second), Balanced (30) or Saver (about 15, less detail).
- Following single apps needs Windows 10 version 2004 or newer. A browser counts as one app, and a paused app and a muted app look the same (both are silent).

### Updates and installing
- **Windows installer, `.deb` package and AppImage**, built automatically for every release, with checksums.
- **Update checks** that are opt-in and never install anything by themselves. Settings, About shows your version and release notes.

---

## Setup and installation

### Download
Get the latest from the [Releases](../../releases) page. Each release has:

| File                              | For                                                                |
| --------------------------------- | ------------------------------------------------------------------ |
| `Tempo-Setup-<version>.exe`       | **Windows, recommended.** A normal installer with a Start menu entry. |
| `tempo.exe`                       | Windows, no install. Run it from anywhere.                          |
| `tempo_<version>-1_amd64.deb`     | Debian, Ubuntu and similar.                                         |
| `Tempo-<version>-x86_64.AppImage` | Any other Linux. Nothing to install.                                |
| `SHA256SUMS.txt`                  | Checksums, if you want to verify a download.                        |

### Windows
1. Download and run `Tempo-Setup-<version>.exe`. It installs just for you (no administrator password) into `%LOCALAPPDATA%\Programs\Tempo`, adds a Start menu entry and can add a desktop shortcut.
2. Windows may warn about an unknown publisher because the files aren't code-signed. Choose **More info**, then **Run anyway**.

### Debian and Ubuntu
```
sudo apt install ./tempo_<version>-1_amd64.deb
```
Tempo then appears in your app menu.

### Other Linux (AppImage)
```
chmod +x Tempo-*.AppImage
./Tempo-*.AppImage
```
It uses the system's OpenGL and xkbcommon libraries, which desktop Linux already has.

On Linux, desktop notifications need `notify-send` (package `libnotify-bin`) and update checks need `curl`. The `.deb` recommends both. The completion sound needs `paplay`, `pw-play` or `aplay`.

### Updating
Tempo never updates itself. Open Settings, About and press **Check for updates**; it shows the newest release and links you to it. An automatic weekly check is available but off until you tick it. To update, quit Tempo (right-click its tray icon, Quit), then install the new version over the old one: run the new installer, `apt install` the new `.deb`, or replace the AppImage file. Your history and settings are kept. [CHANGELOG.md](CHANGELOG.md) lists what changed and any upgrade notes.

### Uninstalling
- **Windows:** Settings, Apps, Installed apps, Tempo, Uninstall. This removes the program, its shortcuts and the "start with Windows" entry, then asks whether to delete your history too. The default answer is **No**.
- **Debian and Ubuntu:** `sudo apt remove tempo`
- **AppImage:** delete the file.

Your history is never deleted silently.

### Where your data lives
Everything is in a single SQLite file. Settings has a Storage section that shows its size, opens the folder and can delete your history.

| System  | Location                          |
| ------- | --------------------------------- |
| Windows | `%LOCALAPPDATA%\Tempo\tempo.db`   |
| Linux   | `~/.local/share/Tempo/tempo.db`   |

CSV exports go to your Documents folder.

---

## Shortcuts and the mini timer

| Shortcut (default) | What it does                                                                 |
| ------------------ | ---------------------------------------------------------------------------- |
| `Ctrl+Alt+P`       | Start, pause or resume whatever is running                                   |
| `Ctrl+Alt+R`       | Cancel the running Pomodoro session (saved as cancelled) or reset the running timer; the stopwatch just pauses and keeps its time |
| `Ctrl+Alt+T`       | Show or hide the Tempo window                                                |
| `Ctrl+Alt+M`       | Show or hide the mini timer                                                  |

- Change them in Settings, Desktop: click a shortcut, then press the new keys. A shortcut needs at least two of Ctrl, Alt and Shift. If another app already owns a combination, Settings says so.
- "Whatever is running" means a running Pomodoro first, then the timer that finishes first, then the stopwatch.
- Starting a focus session by shortcut still needs a task name: if there isn't one, Tempo opens the Pomodoro screen and asks.
- Notifications appear only when Tempo is hidden, minimised or behind other windows, and they go through Windows' own notification system, so Focus Assist applies.
- **Start with Windows** adds a per-user entry (no admin needed). Remove it by unticking the box or in Task Manager's Startup tab. It runs Tempo with `--background`, which keeps the window hidden in the tray.

---

## Build from source

### Windows
Install [Rust](https://rustup.rs) with the MSVC toolchain and the Visual Studio Build Tools ("Desktop development with C++"), which are needed to compile SQLite.
```
cargo build --release
```
The result is a single `target\release\tempo.exe`.

### Linux
Install Rust from [rustup.rs](https://rustup.rs) and the build libraries.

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

### Graphics backend
Tempo uses the OpenGL renderer, which keeps memory and file size low. If it doesn't open on an unusual graphics setup (some virtual machines or remote desktops), build with the other renderer:
```
cargo build --release --no-default-features --features wgpu
```

### Tests
```
cargo test
```

### Measuring performance
With Tempo running (and music playing, if you want to test the ripples):
```powershell
powershell -ExecutionPolicy Bypass -File scripts\measure.ps1 -Seconds 120
```
It reports CPU use and memory at the start, at the end and at the peak.

---

## Releasing a version

1. Set the new `version` in `Cargo.toml`.
2. Add a `## <version>` section to `CHANGELOG.md`, with upgrade notes if needed. The release notes are taken from it.
3. Commit, then tag and push (use your version number):
```
git tag v<version>
git push origin v<version>
```

GitHub builds everything a few minutes later and attaches it to a new Release: the Windows installer and `tempo.exe`, the `.deb`, the AppImage and the checksums. The release stops with an error if the tag doesn't match `Cargo.toml` or the changelog section is missing.

To build the packages yourself, run `cargo build --release` first, then:
- `.deb`: `cargo install cargo-deb`, then `cargo deb --no-build`.
- AppImage: `packaging/linux/build-appimage.sh` (needs [appimagetool](https://github.com/AppImage/appimagetool)).
- Windows installer: `iscc /DAppVersion=<version> packaging\windows\tempo.iss` (needs [Inno Setup](https://jrsoftware.org/isinfo.php)).
