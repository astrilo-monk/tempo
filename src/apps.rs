//! Which apps are making sound, and listening to only the ones you picked.
//!
//! On Windows this uses "process loopback" (Windows 10 version 2004 or newer),
//! which hands over the sound of one app and everything it starts, and nothing
//! else. Apps are remembered by their program name, such as `spotify.exe`, so
//! a choice survives restarting the app.
//!
//! When several chosen apps are playing, Tempo follows the one that started
//! most recently and goes back to the other when it stops.
//!
//! A browser counts as one app: Windows can't separate its tabs.

use std::time::Duration;

/// An app that can be picked in the Ripples screen.
#[derive(Clone, Debug, PartialEq)]
pub struct AppInfo {
    /// Program name in lower case, such as `spotify.exe`.
    pub exe: String,
    pub name: String,
    /// It is open right now.
    pub running: bool,
    /// It is making sound right now.
    pub playing: bool,
}

/// Programs listed as soon as they are open, even before they play anything,
/// with the names people know them by.
const KNOWN: [(&str, &str); 17] = [
    ("spotify.exe", "Spotify"),
    ("ytm-rs.exe", "ytm-rs (YouTube Music)"),
    ("youtube music.exe", "YouTube Music"),
    ("youtube-music.exe", "YouTube Music"),
    ("applemusic.exe", "Apple Music"),
    ("itunes.exe", "iTunes"),
    ("tidal.exe", "TIDAL"),
    ("deezer.exe", "Deezer"),
    ("foobar2000.exe", "foobar2000"),
    ("musicbee.exe", "MusicBee"),
    ("aimp.exe", "AIMP"),
    ("vlc.exe", "VLC"),
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("firefox.exe", "Firefox"),
    ("brave.exe", "Brave"),
    ("opera.exe", "Opera"),
];

pub fn friendly_name(exe: &str) -> String {
    KNOWN
        .iter()
        .find(|(e, _)| *e == exe)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| exe.strip_suffix(".exe").unwrap_or(exe).to_string())
}

/// Turns what someone typed ("Spotify", "vlc.exe") into a program name.
pub fn normalise_exe(typed: &str) -> Option<String> {
    let t = typed.trim().to_lowercase();
    // `|` separates names in the saved setting; the others can't be in a file name.
    if t.is_empty() || t.contains(['|', '/', '\\', ':', '*', '?', '"', '<', '>']) {
        return None;
    }
    Some(if t.ends_with(".exe") { t } else { format!("{t}.exe") })
}

/// What to say when none of the chosen apps is open.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn not_open(chosen: &[String]) -> String {
    match chosen {
        [one] => format!("{} isn't open.", friendly_name(one)),
        _ => "None of your apps is open.".to_string(),
    }
}

/// The apps to show: everything detected, plus chosen apps that aren't open.
/// Playing apps come first, then open ones, each in name order.
pub fn picker_list(detected: &[AppInfo], chosen: &[String]) -> Vec<AppInfo> {
    let mut list = detected.to_vec();
    for exe in chosen {
        if !list.iter().any(|a| &a.exe == exe) {
            list.push(AppInfo { exe: exe.clone(), name: friendly_name(exe), running: false, playing: false });
        }
    }
    list.sort_by_key(|a| (!a.playing, !a.running, a.name.to_lowercase()));
    list
}

/// One row of the system's process list.
#[derive(Clone, Debug)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// Lower case.
    pub exe: String,
}

/// The top processes of an app. Listening to these includes their children,
/// which is where browsers and Spotify actually play their sound.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn roots_of(processes: &[Process], exe: &str) -> Vec<u32> {
    processes
        .iter()
        .filter(|p| p.exe == exe)
        .filter(|p| !processes.iter().any(|q| q.pid == p.parent && q.pid != p.pid && q.exe == exe))
        .map(|p| p.pid)
        .collect()
}

/// The app a sound belongs to. Embedded web views are credited to the app
/// that hosts them.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn owner_of(processes: &[Process], pid: u32) -> Option<String> {
    let mut p = processes.iter().find(|p| p.pid == pid)?;
    for _ in 0..8 {
        if p.exe != "msedgewebview2.exe" {
            break;
        }
        match processes.iter().find(|q| q.pid == p.parent) {
            Some(parent) => p = parent,
            None => break,
        }
    }
    Some(p.exe.clone())
}

/// How long an app may be silent (a gap between songs) before it counts as stopped.
const GRACE: Duration = Duration::from_millis(1500);

/// Picks which of the chosen apps to follow.
#[derive(Default)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub struct Follower {
    /// (program, when it started playing, when it was last heard)
    playing: Vec<(String, Duration, Duration)>,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
impl Follower {
    /// `heard` lists the apps making sound at time `now` (any steady clock).
    /// Returns the app to follow: the one that started most recently.
    pub fn update(&mut self, now: Duration, heard: &[&str]) -> Option<String> {
        self.playing.retain(|(_, _, last)| now.saturating_sub(*last) <= GRACE);
        for exe in heard {
            match self.playing.iter_mut().find(|(e, _, _)| e == exe) {
                Some(entry) => entry.2 = now,
                None => self.playing.push((exe.to_string(), now, now)),
            }
        }
        self.playing.iter().max_by_key(|(_, started, _)| *started).map(|(e, _, _)| e.clone())
    }

    /// Forgets apps that are no longer chosen.
    pub fn retain(&mut self, chosen: &[String]) {
        self.playing.retain(|(e, _, _)| chosen.contains(e));
    }
}

#[cfg(windows)]
pub use win::{listen, scan};

/// Systems without per-app capture. With `TEMPO_FAKE_AUDIO=1` a made-up list is
/// returned so the screen can be tried out.
#[cfg(not(windows))]
pub fn scan() -> Vec<AppInfo> {
    if std::env::var_os("TEMPO_FAKE_AUDIO").is_none() {
        return Vec::new();
    }
    [("spotify.exe", true), ("ytm-rs.exe", false), ("chrome.exe", false)]
        .map(|(exe, playing)| AppInfo { exe: exe.into(), name: friendly_name(exe), running: true, playing })
        .to_vec()
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::audio::{Analyzer, Sink};
    use std::collections::VecDeque;
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
    use std::time::Instant;
    use wasapi::{
        AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, Handle, SampleType,
        SessionState, StreamMode, WaveFormat,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    const SAMPLE_RATE: u32 = 48_000;
    /// Quieter than this (about -54 dB) doesn't count as playing.
    const HEARD: f32 = 0.002;
    const MAX_STREAMS: usize = 8;

    fn processes() -> Vec<Process> {
        let mut out = Vec::new();
        // SAFETY: the snapshot handle is checked and closed, and `entry` has its
        // size set as the API requires.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                out.push(Process {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    exe: String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase(),
                });
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        out
    }

    /// (process id, is making sound) for every audio session on every output.
    fn sessions() -> Vec<(u32, bool)> {
        let mut out = Vec::new();
        let Ok(devices) = DeviceEnumerator::new().and_then(|e| e.get_device_collection(Direction::Render)) else {
            return out;
        };
        for i in 0..devices.get_nbr_devices().unwrap_or(0) {
            let Ok(list) = devices
                .get_device_at_index(i)
                .and_then(|d| d.get_iaudiosessionmanager())
                .and_then(|m| m.get_audiosessionenumerator())
            else {
                continue;
            };
            for n in 0..list.get_count().unwrap_or(0) {
                let Ok(session) = list.get_session(n) else { continue };
                let Ok(state) = session.get_state() else { continue };
                if state == SessionState::Expired {
                    continue;
                }
                // Process 0 is "System sounds".
                let Ok(pid) = session.get_process_id() else { continue };
                if pid == 0 {
                    continue;
                }
                let loud = state == SessionState::Active
                    && session
                        .get_audiometerinformation()
                        .and_then(|m| m.get_peak_value())
                        .map(|p| p > HEARD)
                        .unwrap_or(false);
                out.push((pid, loud));
            }
        }
        out
    }

    /// Apps with an audio session, plus well-known players and browsers that are open.
    pub fn scan() -> Vec<AppInfo> {
        let com = wasapi::initialize_mta();
        let processes = processes();
        let mut out: Vec<AppInfo> = Vec::new();
        let mut add = |exe: String, playing: bool| {
            if exe == "tempo.exe" {
                return;
            }
            match out.iter_mut().find(|a| a.exe == exe) {
                Some(a) => a.playing |= playing,
                None => out.push(AppInfo { name: friendly_name(&exe), exe, running: true, playing }),
            }
        };
        let found = sessions();
        // Everything from the audio system is released by now, and this runs
        // on a short-lived thread.
        if com.is_ok() {
            // SAFETY: pairs with the successful initialise above, and
            // `sessions` has dropped all its COM objects.
            unsafe { wasapi::deinitialize() };
        }
        for (pid, loud) in found {
            if let Some(exe) = owner_of(&processes, pid) {
                add(exe, loud);
            }
        }
        for p in &processes {
            if KNOWN.iter().any(|(e, _)| *e == p.exe) {
                add(p.exe.clone(), false);
            }
        }
        out
    }

    /// The loopback stream of one app.
    struct Stream {
        exe: String,
        pid: u32,
        client: AudioClient,
        capture: AudioCaptureClient,
        /// Must stay open while the stream runs.
        _event: Handle,
        bytes: VecDeque<u8>,
        /// Mono samples read in this round.
        mono: Vec<f32>,
    }

    impl Stream {
        fn open(exe: &str, pid: u32) -> Result<Stream, wasapi::WasapiError> {
            let format = WaveFormat::new(32, 32, SampleType::Float, SAMPLE_RATE as usize, 2, None);
            let mut client = AudioClient::new_application_loopback_client(pid, true)?;
            let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 2_000_000 };
            client.initialize_client(&format, Direction::Capture, mode, None)?;
            let event = client.set_get_eventhandle()?;
            let capture = client.get_audiocaptureclient()?;
            client.start_stream()?;
            Ok(Stream {
                exe: exe.to_string(),
                pid,
                client,
                capture,
                _event: event,
                bytes: VecDeque::new(),
                mono: Vec::new(),
            })
        }

        /// Reads everything waiting. Returns false if the stream has broken.
        fn read(&mut self) -> bool {
            self.mono.clear();
            loop {
                match self.capture.get_next_packet_size() {
                    Ok(Some(n)) if n > 0 => {
                        if self.capture.read_from_device_to_deque(&mut self.bytes).is_err() {
                            return false;
                        }
                    }
                    Ok(_) => break,
                    Err(_) => return false,
                }
            }
            // Two 4-byte floats per frame.
            while self.bytes.len() >= 8 {
                let mut frame = [0u8; 8];
                for (dst, src) in frame.iter_mut().zip(self.bytes.drain(..8)) {
                    *dst = src;
                }
                let [a, b, c, d, e, f, g, h] = frame;
                self.mono.push((f32::from_le_bytes([a, b, c, d]) + f32::from_le_bytes([e, f, g, h])) * 0.5);
            }
            true
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            let _ = self.client.stop_stream();
        }
    }

    /// Listens to the chosen apps until the channel closes. New choices arrive
    /// on the same channel.
    pub fn listen(sink: Sink, control: Receiver<Vec<String>>, mut chosen: Vec<String>, ready: Sender<Result<(), String>>) {
        if let Err(e) = wasapi::initialize_mta().ok() {
            let _ = ready.send(Err(format!("Couldn't start the Windows audio system: {e}")));
            return;
        }
        let _ = ready.send(Ok(()));

        let clock = Instant::now();
        let mut analyzer = Analyzer::new(SAMPLE_RATE);
        let mut follower = Follower::default();
        let mut streams: Vec<Stream> = Vec::new();
        let mut next_scan = Duration::ZERO;
        let mut last_fed = Duration::ZERO;
        let mut mix: Vec<f32> = Vec::new();

        loop {
            match control.recv_timeout(Duration::from_millis(10)) {
                Ok(new) => {
                    chosen = new;
                    follower.retain(&chosen);
                    next_scan = Duration::ZERO;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = clock.elapsed();

            // Once a second, follow apps being opened and closed.
            if now >= next_scan {
                next_scan = now + Duration::from_secs(1);
                let list = processes();
                let wanted: Vec<(&String, u32)> = chosen
                    .iter()
                    .flat_map(|exe| roots_of(&list, exe).into_iter().map(move |pid| (exe, pid)))
                    .take(MAX_STREAMS)
                    .collect();
                streams.retain(|s| wanted.iter().any(|(e, p)| **e == s.exe && *p == s.pid));
                let mut problem = wanted.is_empty().then(|| not_open(&chosen));
                for (exe, pid) in wanted {
                    if streams.iter().any(|s| s.pid == pid) {
                        continue;
                    }
                    match Stream::open(exe, pid) {
                        Ok(s) => streams.push(s),
                        Err(e) => {
                            problem = Some(format!(
                                "Couldn't listen to {}: {e}. Per-app listening needs Windows 10 version 2004 or newer.",
                                friendly_name(exe)
                            ));
                        }
                    }
                }
                sink.set_problem(problem);
            }

            let before = streams.len();
            streams.retain_mut(Stream::read);
            if streams.len() < before {
                next_scan = Duration::ZERO;
            }

            let heard: Vec<&str> = streams
                .iter()
                .filter(|s| s.mono.iter().any(|x| x.abs() > HEARD))
                .map(|s| s.exe.as_str())
                .collect();
            let following = follower.update(now, &heard);
            sink.set_following(following.as_deref());

            mix.clear();
            if let Some(exe) = &following {
                for s in streams.iter().filter(|s| &s.exe == exe) {
                    if s.mono.len() > mix.len() {
                        mix.resize(s.mono.len(), 0.0);
                    }
                    for (m, x) in mix.iter_mut().zip(&s.mono) {
                        *m += x;
                    }
                }
            }
            // A quiet app sends nothing at all, so feed silence to let the
            // picture settle.
            if mix.is_empty() {
                let gap = now.saturating_sub(last_fed);
                if gap >= Duration::from_millis(60) {
                    let n = (gap.min(Duration::from_millis(200)).as_secs_f32() * SAMPLE_RATE as f32) as usize;
                    mix.resize(n, 0.0);
                }
            }
            if !mix.is_empty() && !sink.paused() {
                last_fed = now;
                analyzer.process(mix.iter().copied(), |f| sink.publish(f));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, exe: &str) -> Process {
        Process { pid, parent, exe: exe.into() }
    }

    #[test]
    fn listens_to_the_top_process_of_an_app() {
        let list = [p(10, 1, "explorer.exe"), p(20, 10, "chrome.exe"), p(21, 20, "chrome.exe"), p(22, 21, "chrome.exe"), p(30, 10, "spotify.exe")];
        assert_eq!(roots_of(&list, "chrome.exe"), vec![20]);
        assert_eq!(roots_of(&list, "spotify.exe"), vec![30]);
        assert!(roots_of(&list, "vlc.exe").is_empty());
    }

    #[test]
    fn web_views_belong_to_their_app() {
        let list = [p(5, 1, "player.exe"), p(6, 5, "msedgewebview2.exe"), p(7, 6, "msedgewebview2.exe")];
        assert_eq!(owner_of(&list, 7).as_deref(), Some("player.exe"));
        assert_eq!(owner_of(&list, 99), None);
    }

    #[test]
    fn follows_the_app_that_started_last() {
        let ms = Duration::from_millis;
        let mut f = Follower::default();
        assert_eq!(f.update(ms(0), &[]), None);
        assert_eq!(f.update(ms(10), &["spotify.exe"]).as_deref(), Some("spotify.exe"));
        assert_eq!(f.update(ms(500), &["spotify.exe", "ytm-rs.exe"]).as_deref(), Some("ytm-rs.exe"));
        // A short gap between songs doesn't switch away.
        assert_eq!(f.update(ms(1500), &["spotify.exe"]).as_deref(), Some("ytm-rs.exe"));
        // Silent for longer than the grace period: back to the other one.
        assert_eq!(f.update(ms(2500), &["spotify.exe"]).as_deref(), Some("spotify.exe"));
        assert_eq!(f.update(ms(9000), &[]), None);
    }

    #[test]
    fn unticking_an_app_stops_following_it() {
        let mut f = Follower::default();
        f.update(Duration::ZERO, &["spotify.exe"]);
        f.retain(&[]);
        assert_eq!(f.update(Duration::from_millis(1), &[]), None);
    }

    #[test]
    fn typed_names_become_program_names() {
        assert_eq!(normalise_exe(" Spotify "), Some("spotify.exe".into()));
        assert_eq!(normalise_exe("VLC.exe"), Some("vlc.exe".into()));
        assert_eq!(normalise_exe("YouTube Music"), Some("youtube music.exe".into()));
        assert_eq!(normalise_exe(""), None);
        assert_eq!(normalise_exe("a|b"), None);
    }

    #[test]
    fn says_which_app_is_missing() {
        assert_eq!(not_open(&["spotify.exe".into()]), "Spotify isn't open.");
        assert_eq!(not_open(&["spotify.exe".into(), "vlc.exe".into()]), "None of your apps is open.");
    }

    #[test]
    fn chosen_apps_stay_listed_when_closed() {
        let detected = [AppInfo { exe: "chrome.exe".into(), name: "Google Chrome".into(), running: true, playing: false }];
        let list = picker_list(&detected, &["spotify.exe".into(), "chrome.exe".into()]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].name, "Spotify");
        assert!(!list[1].running);
    }
}
