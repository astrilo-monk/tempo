//! Alert sounds. They are synthesised in code (no audio files to ship), written
//! as a small WAV in memory and handed to the system to play.

use crate::settings::Settings;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const RATE: u32 = 22_050;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundKind {
    Chime,
    Bell,
    Soft,
    Digital,
    Classic,
    /// One of your own files, kept in the sounds folder.
    Custom,
}

impl SoundKind {
    /// The sounds that are generated in code (everything except your own files).
    pub const BUILTIN: [SoundKind; 5] = [
        SoundKind::Chime,
        SoundKind::Bell,
        SoundKind::Soft,
        SoundKind::Digital,
        SoundKind::Classic,
    ];

    pub const ALL: [SoundKind; 6] = [
        SoundKind::Chime,
        SoundKind::Bell,
        SoundKind::Soft,
        SoundKind::Digital,
        SoundKind::Classic,
        SoundKind::Custom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SoundKind::Chime => "Chime",
            SoundKind::Bell => "Bell",
            SoundKind::Soft => "Soft",
            SoundKind::Digital => "Digital",
            SoundKind::Classic => "Classic beeps",
            SoundKind::Custom => "My own sound",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            SoundKind::Chime => "chime",
            SoundKind::Bell => "bell",
            SoundKind::Soft => "soft",
            SoundKind::Digital => "digital",
            SoundKind::Classic => "classic",
            SoundKind::Custom => "custom",
        }
    }

    pub fn from_key(key: &str) -> Option<SoundKind> {
        SoundKind::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// One partial of a note: frequency ratio, loudness, and how fast it fades (per second).
type Partial = (f32, f32, f32);

struct Note {
    start: f32,
    freq: f32,
    len: f32,
    partials: &'static [Partial],
}

const TONE: &[Partial] = &[(1.0, 1.0, 5.0), (2.0, 0.25, 7.0), (3.0, 0.1, 9.0)];
const BELL: &[Partial] = &[
    (1.0, 1.0, 2.2),
    (2.0, 0.6, 2.8),
    (2.76, 0.5, 3.4),
    (5.4, 0.25, 5.0),
    (8.93, 0.12, 7.0),
];
const SOFT: &[Partial] = &[(1.0, 1.0, 3.5), (2.0, 0.12, 5.0)];
const BEEP: &[Partial] = &[(1.0, 1.0, 0.0), (3.0, 0.2, 0.0)];
const PURE: &[Partial] = &[(1.0, 1.0, 0.0)];

fn notes(kind: SoundKind) -> Vec<Note> {
    match kind {
        SoundKind::Chime => vec![
            Note { start: 0.0, freq: 523.25, len: 0.9, partials: TONE },
            Note { start: 0.18, freq: 659.25, len: 0.9, partials: TONE },
            Note { start: 0.36, freq: 783.99, len: 1.2, partials: TONE },
        ],
        SoundKind::Bell => vec![Note { start: 0.0, freq: 660.0, len: 2.2, partials: BELL }],
        SoundKind::Soft => vec![
            Note { start: 0.0, freq: 783.99, len: 1.0, partials: SOFT },
            Note { start: 0.35, freq: 523.25, len: 1.4, partials: SOFT },
        ],
        SoundKind::Digital => (0..3)
            .map(|i| Note { start: i as f32 * 0.16, freq: 1000.0, len: 0.09, partials: BEEP })
            .collect(),
        SoundKind::Classic => [784.0, 988.0, 1175.0]
            .iter()
            .enumerate()
            .map(|(i, f)| Note { start: i as f32 * 0.18, freq: *f, len: 0.16, partials: PURE })
            .collect(),
        SoundKind::Custom => Vec::new(),
    }
}

/// Builds a complete mono 16-bit WAV file for a built-in sound.
/// `volume` is 0 to 100.
pub fn synth_wav(kind: SoundKind, volume: u32) -> Vec<u8> {
    let notes = notes(kind);
    let total = notes.iter().map(|n| n.start + n.len).fold(0.0f32, f32::max) + 0.05;
    let n = (total * RATE as f32) as usize;
    let mut buf = vec![0.0f32; n];

    for note in &notes {
        let first = (note.start * RATE as f32) as usize;
        let count = (note.len * RATE as f32) as usize;
        for i in 0..count {
            let Some(slot) = buf.get_mut(first + i) else { break };
            let t = i as f32 / RATE as f32;
            let fade_in = (t / 0.004).min(1.0);
            let fade_out = ((note.len - t) / 0.012).clamp(0.0, 1.0);
            let mut s = 0.0;
            for (ratio, gain, decay) in note.partials {
                s += (TAU * note.freq * ratio * t).sin() * gain * (-decay * t).exp();
            }
            *slot += s * fade_in * fade_out;
        }
    }

    let peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    let level = 0.85 * (volume.min(100) as f32 / 100.0) / peak;
    let samples: Vec<i16> = buf.iter().map(|s| (s * level * i16::MAX as f32) as i16).collect();
    wav_bytes(&samples)
}

fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

// ---------------------------------------------------------------------------
// Your own sounds
// ---------------------------------------------------------------------------

/// File types offered when adding a sound.
pub const EXTENSIONS: [&str; 6] = ["wav", "mp3", "wma", "m4a", "ogg", "flac"];

/// Alert sounds are short; this keeps the sounds folder small.
const MAX_BYTES: u64 = 5_000_000;

/// Where your own sounds are kept (inside Tempo's data folder).
pub fn sounds_dir() -> PathBuf {
    let dir = crate::db::data_dir().join("sounds");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn has_sound_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTENSIONS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// The names of the sounds you have added, sorted.
pub fn list_custom() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(sounds_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| has_sound_extension(n))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Keeps only a plain file name, so a stored name can never point outside the
/// sounds folder.
fn plain_name(name: &str) -> Option<String> {
    Path::new(name).file_name().and_then(|n| n.to_str()).map(String::from)
}

fn clean_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || " ._-".contains(c) { c } else { '_' })
        .collect()
}

/// Copies a sound into the sounds folder and returns its stored name.
pub fn add_custom(src: &Path) -> Result<String, String> {
    let file = src.file_name().and_then(|n| n.to_str()).ok_or("That isn't a file.")?;
    if !has_sound_extension(file) {
        return Err(format!("Use one of these file types: {}.", EXTENSIONS.join(", ")));
    }
    let size = std::fs::metadata(src).map_err(|_| "Couldn't read that file.")?.len();
    if size > MAX_BYTES {
        return Err("That file is over 5 MB. Alert sounds should be short.".into());
    }
    let dir = sounds_dir();
    let base = clean_name(file);
    let mut name = base.clone();
    let mut n = 2;
    while dir.join(&name).exists() {
        let p = Path::new(&base);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("sound");
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        name = format!("{stem} ({n}).{ext}");
        n += 1;
    }
    std::fs::copy(src, dir.join(&name)).map_err(|e| format!("Couldn't copy that file: {e}"))?;
    Ok(name)
}

/// Deletes one of your own sounds (only the copy in Tempo's folder).
pub fn remove_custom(name: &str) {
    if let Some(n) = plain_name(name) {
        let _ = std::fs::remove_file(sounds_dir().join(n));
    }
}

fn custom_path(name: &str) -> Option<PathBuf> {
    let path = sounds_dir().join(plain_name(name)?);
    path.is_file().then_some(path)
}

// ---------------------------------------------------------------------------
// File picker
// ---------------------------------------------------------------------------

/// Opens the system's file chooser and waits for it. `Ok(None)` means you
/// cancelled. Call this from a background thread.
pub fn pick_file() -> Result<Option<PathBuf>, String> {
    let output = pick_command()?;
    let text = String::from_utf8_lossy(&output).trim().to_string();
    Ok(if text.is_empty() { None } else { Some(PathBuf::from(text)) })
}

#[cfg(windows)]
fn pick_command() -> Result<Vec<u8>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let filter = EXTENSIONS.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
    let script = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
         Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.OpenFileDialog; \
         $d.Title = 'Choose an alert sound'; \
         $d.Filter = 'Sound files|{filter}|All files|*.*'; \
         if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}"
    );
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.stdout)
        .map_err(|_| "Couldn't open a file picker.".to_string())
}

#[cfg(not(windows))]
fn pick_command() -> Result<Vec<u8>, String> {
    let patterns = EXTENSIONS.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" ");
    let attempts: [(&str, Vec<String>); 2] = [
        (
            "zenity",
            vec![
                "--file-selection".into(),
                "--title=Choose an alert sound".into(),
                format!("--file-filter=Sound files | {patterns}"),
            ],
        ),
        (
            "kdialog",
            vec!["--getopenfilename".into(), ".".into(), format!("Sound files ({patterns})")],
        ),
    ];
    for (cmd, args) in attempts {
        if let Ok(out) = std::process::Command::new(cmd).args(&args).output() {
            return Ok(out.stdout);
        }
    }
    Err(format!(
        "No file picker found. Copy your file into {} and it will appear in the list.",
        sounds_dir().display()
    ))
}

// ---------------------------------------------------------------------------
// Playing
// ---------------------------------------------------------------------------

static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn set_error(message: &str) {
    if let Ok(mut e) = LAST_ERROR.lock() {
        *e = Some(message.to_string());
    }
}

/// If the last attempt to play a sound failed, says why (once).
pub fn take_error() -> Option<String> {
    LAST_ERROR.lock().ok().and_then(|mut e| e.take())
}

/// Plays the alert sound chosen in Settings, without blocking the app. If your
/// own file has gone missing it falls back to the Chime.
pub fn play(settings: &Settings) {
    if settings.sound_kind == SoundKind::Custom {
        match custom_path(&settings.sound_file) {
            Some(path) => return play_file(path),
            None => set_error("That sound file is missing, so the Chime played instead."),
        }
        play_wav(synth_wav(SoundKind::Chime, settings.sound_volume));
    } else {
        play_wav(synth_wav(settings.sound_kind, settings.sound_volume));
    }
}

#[cfg(windows)]
fn play_wav(wav: Vec<u8>) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    // SND_SYNC on a worker thread: the buffer stays alive until the sound is done,
    // and the window never waits for it.
    std::thread::spawn(move || unsafe {
        PlaySoundW(wav.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_NODEFAULT | SND_SYNC);
    });
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn play_file(path: PathBuf) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_FILENAME, SND_NODEFAULT, SND_SYNC};
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    static PLAYER: Mutex<()> = Mutex::new(());

    std::thread::spawn(move || {
        let _guard = PLAYER.lock();
        let is_wav = path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("wav")).unwrap_or(false);
        if is_wav {
            let p = wide(&path.to_string_lossy());
            let ok = unsafe { PlaySoundW(p.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_NODEFAULT | SND_SYNC) };
            if ok == 0 {
                set_error("Windows couldn't play that WAV file.");
            }
            return;
        }
        // MP3 and other formats go through the Windows media player (MCI).
        let mci = |cmd: &str| -> u32 {
            let c = wide(cmd);
            unsafe { mciSendStringW(c.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
        };
        mci("close tempoalert");
        let kind = if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("mp3")).unwrap_or(false) {
            " type mpegvideo"
        } else {
            ""
        };
        let open = format!("open \"{}\"{} alias tempoalert", path.display(), kind);
        if mci(&open) != 0 || mci("play tempoalert from 0") != 0 {
            set_error("Windows couldn't play that file. Try an MP3 or WAV.");
        }
    });
}

#[cfg(not(windows))]
fn play_wav(wav: Vec<u8>) {
    let path = std::env::temp_dir().join("tempo-alert.wav");
    if std::fs::write(&path, wav).is_ok() {
        play_file(path);
    }
}

#[cfg(not(windows))]
fn play_file(path: PathBuf) {
    // Use whichever common player is installed; if none is, stay quiet.
    std::thread::spawn(move || {
        for (cmd, args) in [("paplay", vec![]), ("pw-play", vec![]), ("aplay", vec!["-q"])] {
            let status = std::process::Command::new(cmd)
                .args(&args)
                .arg(&path)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            if matches!(status, Ok(s) if s.success()) {
                return;
            }
        }
        set_error("No audio player found (install paplay, pw-play or aplay).");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(wav: &[u8]) -> Vec<i16> {
        wav[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
    }

    #[test]
    fn wav_header_is_valid() {
        let wav = synth_wav(SoundKind::Chime, 70);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(data_len, wav.len() - 44);
        let riff_len = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
        assert_eq!(riff_len, wav.len() - 8);
    }

    #[test]
    fn every_builtin_sound_makes_noise_and_is_short() {
        for kind in SoundKind::ALL.into_iter().filter(|k| *k != SoundKind::Custom) {
            let s = samples(&synth_wav(kind, 80));
            let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(peak > 10_000, "{kind:?} is too quiet: {peak}");
            assert!(s.len() < RATE as usize * 3, "{kind:?} is too long");
        }
    }

    #[test]
    fn volume_scales_loudness() {
        let peak = |v| samples(&synth_wav(SoundKind::Bell, v)).iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak(100) > peak(50) && peak(50) > peak(10));
        assert_eq!(peak(0), 0);
    }

    #[test]
    fn keys_round_trip() {
        for kind in SoundKind::ALL {
            assert_eq!(SoundKind::from_key(kind.key()), Some(kind));
        }
        assert_eq!(SoundKind::from_key("nope"), None);
    }

    #[test]
    fn only_sound_files_are_accepted() {
        assert!(has_sound_extension("ding.mp3"));
        assert!(has_sound_extension("Ding.WAV"));
        assert!(!has_sound_extension("notes.txt"));
        assert!(!has_sound_extension("noextension"));
    }

    #[test]
    fn names_cannot_escape_the_sounds_folder() {
        assert_eq!(plain_name("../../secret.mp3").as_deref(), Some("secret.mp3"));
        assert_eq!(plain_name("a/b/c.wav").as_deref(), Some("c.wav"));
        assert_eq!(clean_name("my<sound>?.mp3"), "my_sound__.mp3");
    }

    /// `TEMPO_DUMP_DIR=/some/dir cargo test dump_samples` writes one WAV per sound.
    #[test]
    fn dump_samples() {
        let Ok(dir) = std::env::var("TEMPO_DUMP_DIR") else { return };
        for kind in SoundKind::ALL.into_iter().filter(|k| *k != SoundKind::Custom) {
            std::fs::write(format!("{dir}/tempo-{}.wav", kind.key()), synth_wav(kind, 80)).unwrap();
        }
    }
}
