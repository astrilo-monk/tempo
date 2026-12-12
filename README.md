# Tempo

A personal desktop app for Windows and Linux, written in Rust. It has a clock, timers, a Pomodoro, and a stopwatch, and it keeps a history of what you did so you can see where your time goes.

## Features

- **Clock**: local time with 12h/24h toggle and world clocks (any IANA zone, e.g. `Asia/Kolkata`).
- **Timer**: presets (5 min, 10 min, 25 min, 1 hour) and a **+** button that opens a popup to set hours, minutes, seconds and a name. Several timers can run at once.
- **Pomodoro**: write what you're working on, then start. Focus, short break and long break lengths are editable right on the screen (with presets), phases can auto-advance, and recent tasks are one click away. Session dots fill as you go.
- **Stopwatch**: laps with best and worst highlighted, optional label, save to history.
- **Stats**: time today and over 7 or 30 days, sessions, daily average, streak, daily chart, time per task (for example, how long you spent on Compiler Design), full history, CSV export.
- A banner and taskbar attention request when a timer or Pomodoro phase ends, plus a sound on Windows. Timers keep running while the window is minimised.

## Where your data lives

Everything stays on your computer in a single SQLite file.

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

Differences on Linux: no completion sound (the chime is Windows-only), and whether the taskbar entry flashes depends on your desktop environment.

## Tests

```
cargo test
```