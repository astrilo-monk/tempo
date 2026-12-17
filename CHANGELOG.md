# Changelog

All notable changes to Tempo are listed here, newest first. Tempo follows [semantic versioning](https://semver.org): a new major version number means something you rely on changed.

## 0.4.0

### Added

- **Native desktop integration.** A system tray icon (Windows) that keeps Tempo and its timers running when you close the window, global keyboard shortcuts you can change, desktop notifications when a timer or session ends, an optional "start when I sign in" setting, and a small always-on-top mini timer. All are in Settings, Desktop.
- **Installing and updating.** A Windows installer, a Linux AppImage and a Debian/Ubuntu `.deb` package, built automatically for each release, with checksums.
- **Update checks.** Settings, About shows the installed version and can check GitHub for a newer release. An automatic weekly check is available but off until you switch it on. Tempo never downloads or installs anything by itself.
- **More sound-ripple options.** Circle, compact, ambient and configurable ASCII styles, custom colour palettes with saved profiles, frame-rate modes, a choice of audio output device that reconnects by itself and explains silence, and drawing pauses while the window is in the tray or minimised.

### Upgrade notes

- **Your history is kept.** Nothing in your history file changes in this version, and installing over an older version leaves your data alone.
- Closing the window on Windows now hides Tempo in the tray instead of quitting. Turn this off in Settings, Desktop, or choose Quit from the tray menu.
- The reset shortcut and the mini timer's Cancel button save an unfinished Pomodoro as a cancelled session.

## 0.3.0

### Added

- **Session outcomes.** Focus sessions end as completed, cancelled, interrupted or abandoned, with optional notes and reasons you can search.
- **Daily focus target and day review** in Stats.
- **Routines:** your own focus and break sequences.
- **Session recovery** after a crash, restart or sleep.

### Upgrade notes

- **Your history is kept.** Opening 0.3.0 adds a few columns (end time, outcome, reason, note) to your existing history file. Nothing already stored is changed or removed. Sessions saved before 0.3.0 simply have no outcome.
- **Going back to an older version:** older versions ignore the new columns, but they won't show outcomes or notes. If you might go back, copy `tempo.db` somewhere safe first (Settings, Storage, Open data folder).

## 0.2.0

### Added

- **Sound ripples that follow only the apps you choose** (Spotify, ytm-rs, a browser and so on), with a spectrum-based wave, rings on strong beats, and a choice of soft, line or ASCII drawing.
- A Ripples screen to pick the apps, the style and the colours.

## 0.1.0

First release: clock with world clocks, timers, Pomodoro, stopwatch, history with stats and CSV export, custom sounds, and a Windows build published on the Releases page.
