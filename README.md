# Tempo

A personal desktop app for Windows, written in Rust. It has a clock, timers, a Pomodoro, and a stopwatch, and it keeps a history of what you did so you can see where your time goes.

## Features

- **Clock**: local time with 12h/24h toggle and world clocks (any IANA zone, e.g. `Asia/Kolkata`).
- **Timer**: presets and custom times, several timers at once, optional labels.
- **Pomodoro**: focus, short break and long break with adjustable lengths, auto-advance, and a task label per session.
- **Stopwatch**: laps with best and worst highlighted, optional label, save to history.
- **Stats**: time today and over 7 or 30 days, sessions, daily average, streak, daily chart, time by label, full history, CSV export.
- Sound and taskbar flash when a timer or Pomodoro phase ends. Timers keep running while the window is minimised.

All data stays on your computer in `%LOCALAPPDATA%\Tempo\tempo.db` (SQLite).

## Build and run

You need [Rust](https://rustup.rs) with the MSVC toolchain.

```
cargo run --release
```

The release build is a single `tempo.exe` in `target\release`.

## Tests

```
cargo test
```
