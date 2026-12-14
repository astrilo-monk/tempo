//! Listens to what the computer is playing and boils it down to a few numbers.
//!
//! Nothing is recorded or stored: each short slice of sound is reduced to its
//! bass, mid and treble strength plus an "a beat just hit" signal, then thrown
//! away. The only memory is a 2048-sample window and some tables (about 40 KB).
//! The listener only exists while the visualizer is switched on.
//!
//! On Windows it uses WASAPI "loopback", either of everything you hear or of
//! just the apps you picked (see `apps.rs`). Other systems have no listener yet.
//!
//! The bands are approximate: they tell you how much low, middle and high
//! frequency energy there is, not which instrument is playing.

use eframe::egui;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Number of points in the spectrum that shapes the wave, low to high.
pub const SPECTRUM: usize = 32;

/// Whose sound to listen to.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Everything played through one output device. An empty name means
    /// whatever Windows is using by default.
    Everything(String),
    /// Only these programs (lower case, such as `spotify.exe`).
    Apps(Vec<String>),
}

impl Default for Source {
    fn default() -> Self {
        Source::Everything(String::new())
    }
}

/// Which output to listen to: the wanted one if it is there, otherwise the
/// default. The flag is true when the wanted one is missing.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn pick_device(wanted: &str, available: &[String], default: Option<&str>) -> Option<(String, bool)> {
    if !wanted.is_empty() && available.iter().any(|d| d == wanted) {
        return Some((wanted.to_string(), false));
    }
    default.map(|d| (d.to_string(), !wanted.is_empty()))
}

/// The names of the output devices, for the Ripples screen.
#[cfg(windows)]
pub fn output_devices() -> Vec<String> {
    use cpal::traits::HostTrait;
    let Ok(devices) = cpal::default_host().output_devices() else { return Vec::new() };
    devices.filter_map(|d| device_name(&d)).collect()
}

#[cfg(not(windows))]
pub fn output_devices() -> Vec<String> {
    if std::env::var_os("TEMPO_FAKE_AUDIO").is_none() {
        return Vec::new();
    }
    vec!["Speakers (made up)".into(), "Headphones (made up)".into()]
}

#[cfg(windows)]
fn device_name(device: &cpal::Device) -> Option<String> {
    use cpal::traits::DeviceTrait;
    device.description().ok().map(|d| d.name().to_string())
}

/// Sound older than this is over. Windows sends nothing at all while nothing
/// plays, so without this the last values would stay on screen.
const STALE: Duration = Duration::from_millis(400);

/// Milliseconds on a clock that only goes forward, never zero.
fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// What the listener last heard, as plain numbers. Every value is 0.0 to 1.0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Features {
    /// Low frequencies (about 20 to 250 Hz).
    pub bass: f32,
    /// Middle frequencies (about 250 Hz to 4 kHz).
    pub mids: f32,
    /// High frequencies (about 4 kHz and up).
    pub treble: f32,
    /// Overall loudness relative to recent loudness.
    pub level: f32,
    /// Finer detail from low to high, for the shape of the wave.
    pub spectrum: [f32; SPECTRUM],
}

/// Shared between the audio thread (writes) and the UI (reads).
#[derive(Default)]
pub struct Shared {
    beat_seq: AtomicU32,
    beat_strength: AtomicU32,
    bass: AtomicU32,
    mids: AtomicU32,
    treble: AtomicU32,
    level: AtomicU32,
    loud: AtomicBool,
    /// Nothing is on screen, so don't analyse.
    paused: AtomicBool,
    spectrum: [AtomicU32; SPECTRUM],
    /// When sound was last analysed.
    heard_at: AtomicU64,
    /// The output device being listened to.
    device: Mutex<Option<String>>,
    /// The chosen app being followed.
    following: Mutex<Option<String>>,
    /// Why a chosen app can't be heard.
    problem: Mutex<Option<String>>,
}

fn store(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Relaxed);
}

fn load(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Relaxed))
}

impl Shared {
    /// Goes up by one every time a beat is heard.
    pub fn beat_seq(&self) -> u32 {
        self.beat_seq.load(Relaxed)
    }
    /// How hard the last beat hit, 0.25 to 1.0.
    pub fn beat_strength(&self) -> f32 {
        load(&self.beat_strength)
    }
    /// The latest band energies. The four values are read one after another, so
    /// they can be a few milliseconds apart; that is fine for animation.
    pub fn features(&self) -> Features {
        if self.stale() {
            return Features::default();
        }
        Features {
            bass: load(&self.bass),
            mids: load(&self.mids),
            treble: load(&self.treble),
            level: load(&self.level),
            spectrum: std::array::from_fn(|i| load(&self.spectrum[i])),
        }
    }
    fn stale(&self) -> bool {
        // Zero means nothing has been heard yet.
        let at = self.heard_at.load(Relaxed);
        at == 0 || now_ms().saturating_sub(at) > STALE.as_millis() as u64
    }
    pub fn device(&self) -> Option<String> {
        self.device.lock().ok().and_then(|d| d.clone())
    }
    pub fn set_paused(&self, paused: bool) {
        if self.paused.swap(paused, Relaxed) != paused && paused {
            for a in [&self.bass, &self.mids, &self.treble, &self.level].into_iter().chain(&self.spectrum) {
                store(a, 0.0);
            }
            self.loud.store(false, Relaxed);
        }
    }
    pub fn paused(&self) -> bool {
        self.paused.load(Relaxed)
    }
    pub fn following(&self) -> Option<String> {
        self.following.lock().ok().and_then(|f| f.clone())
    }
    pub fn problem(&self) -> Option<String> {
        self.problem.lock().ok().and_then(|f| f.clone())
    }
}

// ---------------------------------------------------------------------------
// FFT (small, no dependency)
// ---------------------------------------------------------------------------

/// Samples per analysis window. At 48 kHz that is about 43 ms, which resolves
/// bass to roughly 23 Hz per step.
pub const FFT_SIZE: usize = 2048;
/// New samples between analyses (about 10 ms at 48 kHz).
pub const HOP: usize = 512;

/// An in-place radix-2 FFT with tables built once.
pub struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<u16>,
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n <= 1 << 15);
        let bits = n.trailing_zeros();
        let rev = (0..n)
            .map(|i| (i.reverse_bits() >> (usize::BITS - bits)) as u16)
            .collect();
        let step = -std::f32::consts::TAU / n as f32;
        Self {
            n,
            cos: (0..n / 2).map(|k| (step * k as f32).cos()).collect(),
            sin: (0..n / 2).map(|k| (step * k as f32).sin()).collect(),
            rev,
        }
    }

    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        debug_assert!(re.len() == n && im.len() == n);
        for i in 0..n {
            let j = self.rev[i] as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let stride = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..half {
                    let (c, s) = (self.cos[k * stride], self.sin[k * stride]);
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
    }
}

// ---------------------------------------------------------------------------
// Analysis (pure maths, no audio device needed)
// ---------------------------------------------------------------------------

/// One summary per `HOP` samples.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub features: Features,
    /// Set when a beat starts in this slice; the value is its strength (0.25 to 1).
    pub beat: Option<f32>,
}

/// Beats closer together than this are treated as one.
const MIN_GAP: f32 = 0.22;
/// Quieter than this is silence, whatever the average says.
const BASS_FLOOR: f32 = 0.004;
/// Band energy below this (about -50 dB) counts as nothing.
const BAND_GATE: f32 = 0.003;
/// The smallest "loudest recently" mark a band is measured against.
const BAND_REF_FLOOR: f32 = 0.02;

const BAND_EDGES_HZ: [f32; 4] = [20.0, 250.0, 4000.0, 20000.0];

pub struct Analyzer {
    dt: f32,
    // time-domain beat detector
    low_a: f32,
    low: f32,
    e_bass: f32,
    e_all: f32,
    count: usize,
    avg_bass: f32,
    prev_bass: f32,
    since_beat: f32,
    reference: f32,
    avg_k: f32,
    ref_decay: f32,
    // frequency analysis
    fft: Fft,
    hann: Vec<f32>,
    hann_power: f32,
    history: Vec<f32>,
    write: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    /// (first bin, one past the last bin) for bass, mids and treble.
    bins: [(usize, usize); 3],
    band_ref: [f32; 3],
    /// Bin range and high-frequency boost of each spectrum point.
    points: [(usize, usize, f32); SPECTRUM],
    point_ref: f32,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.clamp(8000, 384_000) as f32;
        let dt = HOP as f32 / sr;
        let bin_hz = sr / FFT_SIZE as f32;
        let nyquist = sr / 2.0;
        let bin = |hz: f32| ((hz.min(nyquist * 0.98) / bin_hz).round() as usize).clamp(1, FFT_SIZE / 2 - 1);
        let edges = BAND_EDGES_HZ.map(bin);
        let hann: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        let hann_power = hann.iter().map(|w| w * w).sum();
        // Spread evenly in pitch from 40 Hz to 12 kHz. Music has much less
        // energy up high, so higher points are boosted to stay visible.
        let hz = |i: usize| 40.0 * 300.0_f32.powf(i as f32 / SPECTRUM as f32);
        let points = std::array::from_fn(|i| {
            let lo = bin(hz(i));
            let hi = bin(hz(i + 1)).max(lo + 1);
            (lo, hi, (hz(i) / 200.0).max(1.0).powf(0.35))
        });
        Self {
            points,
            point_ref: BAND_REF_FLOOR,
            dt,
            low_a: 1.0 - (-std::f32::consts::TAU * 150.0 / sr).exp(),
            low: 0.0,
            e_bass: 0.0,
            e_all: 0.0,
            count: 0,
            avg_bass: 0.0,
            prev_bass: 0.0,
            since_beat: MIN_GAP,
            reference: 0.02,
            avg_k: 1.0 - (-dt / 0.5).exp(),
            ref_decay: (-dt / 30.0).exp(),
            fft: Fft::new(FFT_SIZE),
            hann,
            hann_power,
            history: vec![0.0; FFT_SIZE],
            write: 0,
            re: vec![0.0; FFT_SIZE],
            im: vec![0.0; FFT_SIZE],
            bins: [
                (edges[0], edges[1].max(edges[0] + 1)),
                (edges[1].max(edges[0] + 1), edges[2].max(edges[1] + 2)),
                (edges[2].max(edges[1] + 2), edges[3].max(edges[2] + 3).min(FFT_SIZE / 2)),
            ],
            band_ref: [BAND_REF_FLOOR; 3],
        }
    }

    /// Feeds mono samples; `emit` is called once per finished slice.
    pub fn process(&mut self, samples: impl Iterator<Item = f32>, mut emit: impl FnMut(Frame)) {
        for x in samples {
            let x = if x.is_finite() { x.clamp(-4.0, 4.0) } else { 0.0 };
            self.low += self.low_a * (x - self.low);
            self.e_bass += self.low * self.low;
            self.e_all += x * x;
            self.history[self.write] = x;
            self.write = (self.write + 1) % FFT_SIZE;
            self.count += 1;
            if self.count >= HOP {
                emit(self.finish_window());
            }
        }
    }

    fn finish_window(&mut self) -> Frame {
        let n = self.count as f32;
        let bass_rms = (self.e_bass / n).sqrt();
        let all = (self.e_all / n).sqrt();
        self.count = 0;
        self.e_bass = 0.0;
        self.e_all = 0.0;

        // A slowly fading "loudest recently" mark, so quiet and loud songs both
        // fill the 0..1 range.
        self.reference = (self.reference * self.ref_decay).max(all).max(0.02);

        // Beats: a sudden jump in bass compared with its recent average.
        self.since_beat += self.dt;
        if self.avg_bass == 0.0 {
            self.avg_bass = bass_rms;
        }
        let onset = bass_rms > self.avg_bass * 1.6 + BASS_FLOOR && bass_rms >= self.prev_bass;
        let beat = if onset && self.since_beat >= MIN_GAP {
            self.since_beat = 0.0;
            Some(((bass_rms / self.avg_bass.max(1e-4) - 1.0) / 4.0).clamp(0.25, 1.0))
        } else {
            None
        };
        self.avg_bass += (bass_rms - self.avg_bass) * self.avg_k;
        self.prev_bass = bass_rms;

        let [bass, mids, treble] = self.band_energies();
        let spectrum = self.spectrum();
        Frame {
            features: Features {
                bass,
                mids,
                treble,
                level: (all / self.reference).clamp(0.0, 1.0),
                spectrum,
            },
            beat,
        }
    }

    /// Runs the FFT over the latest window and returns bass, mids and treble.
    fn band_energies(&mut self) -> [f32; 3] {
        // Oldest sample first.
        for i in 0..FFT_SIZE {
            self.re[i] = self.history[(self.write + i) % FFT_SIZE] * self.hann[i];
            self.im[i] = 0.0;
        }
        self.fft.forward(&mut self.re, &mut self.im);

        // For a steady tone this equals its RMS, the same scale as `all`.
        let scale = 2.0 / (FFT_SIZE as f32 * self.hann_power);
        let mut out = [0.0; 3];
        for (b, (lo, hi)) in self.bins.into_iter().enumerate() {
            let power: f32 = (lo..hi).map(|k| self.re[k] * self.re[k] + self.im[k] * self.im[k]).sum();
            let rms = (power * scale).sqrt();
            self.band_ref[b] = (self.band_ref[b] * self.ref_decay).max(rms).max(BAND_REF_FLOOR);
            out[b] = ((rms - BAND_GATE) / (self.band_ref[b] - BAND_GATE)).clamp(0.0, 1.0);
        }
        out
    }

    /// Finer bands from the FFT that `band_energies` just ran.
    fn spectrum(&mut self) -> [f32; SPECTRUM] {
        let scale = 2.0 / (FFT_SIZE as f32 * self.hann_power);
        let rms: [f32; SPECTRUM] = std::array::from_fn(|i| {
            let (lo, hi, boost) = self.points[i];
            let power: f32 = (lo..hi).map(|k| self.re[k] * self.re[k] + self.im[k] * self.im[k]).sum();
            (power * scale).sqrt() * boost
        });
        // One shared reference, so the loud parts of the song stand out from the rest.
        let peak = rms.iter().copied().fold(0.0, f32::max);
        self.point_ref = (self.point_ref * self.ref_decay.powi(8)).max(peak).max(BAND_REF_FLOOR);
        rms.map(|v| ((v - BAND_GATE) / (self.point_ref - BAND_GATE)).clamp(0.0, 1.0))
    }
}

// ---------------------------------------------------------------------------
// The listener
// ---------------------------------------------------------------------------

/// Publishes analysis results and wakes the window when something starts, so
/// the app does no polling while it is quiet.
#[derive(Clone)]
pub struct Sink {
    shared: Arc<Shared>,
    ctx: egui::Context,
}

impl Sink {
    /// True while the sound doesn't need analysing.
    pub fn paused(&self) -> bool {
        self.shared.paused()
    }

    pub fn publish(&self, f: Frame) {
        let s = &self.shared;
        if s.paused() {
            return;
        }
        let resumed = s.stale();
        s.heard_at.store(now_ms(), Relaxed);
        store(&s.bass, f.features.bass);
        store(&s.mids, f.features.mids);
        store(&s.treble, f.features.treble);
        store(&s.level, f.features.level);
        for (slot, v) in s.spectrum.iter().zip(f.features.spectrum) {
            store(slot, v);
        }
        let mut wake = false;
        if let Some(strength) = f.beat {
            store(&s.beat_strength, strength);
            s.beat_seq.fetch_add(1, Relaxed);
            wake = true;
        }
        // Wake the window when sound starts after quiet.
        let loud = f.features.level > 0.03;
        if (s.loud.swap(loud, Relaxed) != loud || resumed) && loud {
            wake = true;
        }
        if wake {
            self.ctx.request_repaint();
        }
    }

    pub fn set_following(&self, exe: Option<&str>) {
        if let Ok(mut current) = self.shared.following.lock() {
            if current.as_deref() != exe {
                *current = exe.map(String::from);
                self.ctx.request_repaint();
            }
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_device(&self, name: Option<String>) {
        if let Ok(mut current) = self.shared.device.lock() {
            if *current != name {
                *current = name;
                self.ctx.request_repaint();
            }
        }
    }

    /// What is stopping sound from being heard, if anything.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_problem(&self, problem: Option<String>) {
        if let Ok(mut current) = self.shared.problem.lock() {
            if *current != problem {
                *current = problem;
                self.ctx.request_repaint();
            }
        }
    }
}

/// A running listener. Dropping it stops listening and frees everything.
pub struct Capture {
    pub shared: Arc<Shared>,
    /// Sends new app choices. Closing it stops the thread.
    control: mpsc::Sender<Vec<String>>,
    /// Reports whether listening started, until it has.
    ready: Option<mpsc::Receiver<Result<(), String>>>,
}

impl Capture {
    pub fn start(ctx: egui::Context, source: &Source) -> Result<Capture, String> {
        let shared = Arc::new(Shared::default());
        let sink = Sink { shared: shared.clone(), ctx };
        let (control, control_rx) = mpsc::channel::<Vec<String>>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let source = source.clone();
        std::thread::Builder::new()
            .name("tempo-audio".into())
            .stack_size(512 * 1024)
            .spawn(move || run(sink, source, control_rx, ready_tx))
            .map_err(|e| format!("Couldn't start the sound listener: {e}"))?;
        Ok(Capture { shared, control, ready: Some(ready_rx) })
    }

    /// Why listening couldn't start, once that is known. Never waits.
    pub fn failure(&mut self) -> Option<String> {
        match self.ready.as_ref()?.try_recv() {
            Err(mpsc::TryRecvError::Empty) => None,
            Ok(Ok(())) => {
                self.ready = None;
                None
            }
            Ok(Err(e)) => Some(e),
            Err(mpsc::TryRecvError::Disconnected) => Some("The sound listener didn't start.".into()),
        }
    }

    /// Changes which apps a per-app listener follows.
    pub fn set_apps(&self, apps: Vec<String>) {
        let _ = self.control.send(apps);
    }
}

#[cfg(windows)]
fn run(sink: Sink, source: Source, control: mpsc::Receiver<Vec<String>>, ready: mpsc::Sender<Result<(), String>>) {
    let wanted = match source {
        Source::Apps(apps) => return crate::apps::listen(sink, control, apps, ready),
        Source::Everything(device) => device,
    };
    let _ = ready.send(Ok(()));
    // Keep listening to the right device: it may be unplugged, come back, or
    // Windows may switch its default. A stream that fails is reopened.
    let mut open: Option<(cpal::Stream, String, Arc<AtomicBool>)> = None;
    loop {
        match find_device(&wanted) {
            Ok((device, name, missing)) => {
                if open.as_ref().is_some_and(|(_, n, broken)| *n != name || broken.load(Relaxed)) {
                    open = None;
                }
                let mut problem = missing.then(|| format!("{wanted} isn't available, so {name} is being used."));
                if open.is_none() {
                    let broken = Arc::new(AtomicBool::new(false));
                    match open_loopback(&device, sink.clone(), broken.clone()) {
                        Ok(stream) => open = Some((stream, name.clone(), broken)),
                        Err(e) => problem = Some(e),
                    }
                }
                sink.set_device(open.as_ref().map(|(_, n, _)| n.clone()));
                sink.set_problem(problem);
            }
            Err(e) => {
                open = None;
                sink.set_device(None);
                sink.set_problem(Some(e));
            }
        }
        // Dropping the Capture closes the channel and ends the thread.
        match control.recv_timeout(Duration::from_secs(2)) {
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

/// The device to listen to, its name, and whether the wanted one is missing.
#[cfg(windows)]
fn find_device(wanted: &str) -> Result<(cpal::Device, String, bool), String> {
    use cpal::traits::HostTrait;
    const NONE: &str = "No sound output device was found.";

    let host = cpal::default_host();
    let default = host.default_output_device();
    let default_name = default.as_ref().and_then(device_name);
    // The full list is only needed when a particular device was chosen.
    let devices: Vec<cpal::Device> = match host.output_devices() {
        Ok(list) if !wanted.is_empty() => list.collect(),
        _ => Vec::new(),
    };
    let names: Vec<String> = devices.iter().filter_map(device_name).collect();
    let (name, missing) = pick_device(wanted, &names, default_name.as_deref()).ok_or(NONE)?;
    let device = devices
        .into_iter()
        .find(|d| device_name(d).as_deref() == Some(name.as_str()))
        .or(default)
        .ok_or(NONE)?;
    Ok((device, name, missing))
}

#[cfg(windows)]
fn open_loopback(device: &cpal::Device, sink: Sink, broken: Arc<AtomicBool>) -> Result<cpal::Stream, String> {
    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, StreamTrait};

    // Listening to an *output* device captures what it is playing (loopback).
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Couldn't read the sound device settings: {e}"))?;
    let config = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(device, config, sink, broken),
        SampleFormat::I16 => build::<i16>(device, config, sink, broken),
        SampleFormat::I32 => build::<i32>(device, config, sink, broken),
        other => Err(format!("Unsupported sound format: {other:?}")),
    }?;
    stream.play().map_err(|e| format!("Couldn't start listening: {e}"))?;
    Ok(stream)
}

#[cfg(windows)]
fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    sink: Sink,
    broken: Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + Send + 'static,
    f32: cpal::FromSample<T>,
{
    use cpal::traits::DeviceTrait;
    #[allow(unused_imports)]
    use cpal::Sample;

    let channels = config.channels.max(1) as usize;
    let mut analyzer = Analyzer::new(config.sample_rate);
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                if sink.paused() {
                    return;
                }
                let mono = data.chunks(channels).map(|frame| {
                    frame.iter().map(|s| (*s).to_sample::<f32>()).sum::<f32>() / channels as f32
                });
                analyzer.process(mono, |f| sink.publish(f));
            },
            move |e| {
                eprintln!("sound listener: {e}");
                broken.store(true, Relaxed);
            },
            None,
        )
        .map_err(|e| format!("Couldn't listen to the sound output: {e}"))
}

/// Only for trying the visuals on systems without a listener: set
/// `TEMPO_FAKE_AUDIO=1` and a made-up drum loop with a pad plays into the analyser.
#[cfg(not(windows))]
fn run(sink: Sink, source: Source, control: mpsc::Receiver<Vec<String>>, ready: mpsc::Sender<Result<(), String>>) {
    if std::env::var_os("TEMPO_FAKE_AUDIO").is_none() {
        let _ = ready.send(Err("Sound-reactive visuals need Windows for now.".into()));
        sink.ctx.request_repaint();
        return;
    }
    let _ = ready.send(Ok(()));
    let mut apps = match source {
        Source::Apps(apps) => apps,
        Source::Everything(device) => {
            let devices = output_devices();
            if let Some((name, _)) = pick_device(&device, &devices, devices.first().map(String::as_str)) {
                sink.set_device(Some(name));
            }
            Vec::new()
        }
    };
    let sr = 48_000u32;
    let mut analyzer = Analyzer::new(sr);
    let mut t = 0usize;
    let start = std::time::Instant::now();
    let mut n = 0u32;
    loop {
        match control.try_recv() {
            Ok(new) => apps = new,
            Err(mpsc::TryRecvError::Disconnected) => return,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        sink.set_following(apps.first().map(String::as_str));
        if !sink.paused() {
            analyzer.process(drum_loop(t, HOP, sr), |f| sink.publish(f));
        }
        t += HOP;
        n += 1;
        let due = std::time::Duration::from_secs_f64(n as f64 * HOP as f64 / sr as f64);
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
    }
}

/// A kick every half second, a little hi-hat noise, and a slowly swelling chord.
#[cfg(any(not(windows), test))]
pub fn drum_loop(start: usize, len: usize, sr: u32) -> impl Iterator<Item = f32> {
    (start..start + len).map(move |i| {
        let t = i as f32 / sr as f32;
        let tau = std::f32::consts::TAU;
        let since_kick = t % 0.5;
        let kick = (tau * 55.0 * since_kick).sin() * (-since_kick * 14.0).exp() * 0.8;
        let since_hat = (t + 0.25) % 0.5;
        // Cheap deterministic "noise".
        let noise = ((i as f32 * 12.9898).sin() * 43758.545).fract() * 2.0 - 1.0;
        let hat = noise * (-since_hat * 60.0).exp() * 0.15;
        let swell = 0.5 + 0.5 * (tau * t / 6.0).sin();
        let pad = ((tau * 440.0 * t).sin() + (tau * 660.0 * t).sin() * 0.7) * 0.07 * swell;
        kick + hat + pad
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn run_samples(samples: impl Iterator<Item = f32>, sr: u32) -> Vec<Frame> {
        let mut a = Analyzer::new(sr);
        let mut out = Vec::new();
        a.process(samples, |f| out.push(f));
        out
    }

    fn sine(hz: f32, amp: f32, secs: f32, sr: u32) -> impl Iterator<Item = f32> {
        (0..(sr as f32 * secs) as usize)
            .map(move |i| (std::f32::consts::TAU * hz * i as f32 / sr as f32).sin() * amp)
    }

    /// The average of one feature over the last second of a run.
    fn settled(frames: &[Frame], pick: impl Fn(&Features) -> f32) -> f32 {
        let tail = &frames[frames.len().saturating_sub(90)..];
        tail.iter().map(|f| pick(&f.features)).sum::<f32>() / tail.len() as f32
    }

    #[test]
    fn fft_matches_a_plain_dft() {
        let n = 64;
        let fft = Fft::new(n);
        let x: Vec<f32> = (0..n).map(|i| ((i * 7 % 13) as f32 - 6.0) / 6.0).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        fft.forward(&mut re, &mut im);
        for k in 0..n {
            let (mut sr_, mut si) = (0.0f32, 0.0f32);
            for (t, v) in x.iter().enumerate() {
                let a = -std::f32::consts::TAU * (k * t) as f32 / n as f32;
                sr_ += v * a.cos();
                si += v * a.sin();
            }
            assert!((re[k] - sr_).abs() < 1e-3 && (im[k] - si).abs() < 1e-3, "bin {k}");
        }
    }

    #[test]
    fn each_band_answers_to_its_own_frequencies() {
        for (hz, want) in [(60.0, 0usize), (1000.0, 1), (9000.0, 2)] {
            let frames = run_samples(sine(hz, 0.5, 3.0, SR), SR);
            let f = [
                settled(&frames, |f| f.bass),
                settled(&frames, |f| f.mids),
                settled(&frames, |f| f.treble),
            ];
            assert!(f[want] > 0.8, "{hz} Hz: bands {f:?}");
            for (i, v) in f.iter().enumerate() {
                if i != want {
                    assert!(*v < 0.1, "{hz} Hz leaks into band {i}: {f:?}");
                }
            }
        }
    }

    #[test]
    fn bands_work_at_other_sample_rates() {
        for sr in [44_100, 96_000] {
            let frames = run_samples(sine(1000.0, 0.5, 3.0, sr), sr);
            assert!(settled(&frames, |f| f.mids) > 0.8, "{sr}");
            assert!(settled(&frames, |f| f.bass) < 0.1, "{sr}");
            assert!(settled(&frames, |f| f.treble) < 0.1, "{sr}");
        }
    }

    #[test]
    fn a_mix_lights_up_several_bands() {
        let mix = (0..SR as usize * 3).map(|i| {
            let t = i as f32 / SR as f32;
            let tau = std::f32::consts::TAU;
            (tau * 60.0 * t).sin() * 0.3 + (tau * 1000.0 * t).sin() * 0.3 + (tau * 9000.0 * t).sin() * 0.3
        });
        let frames = run_samples(mix, SR);
        assert!(settled(&frames, |f| f.bass) > 0.8);
        assert!(settled(&frames, |f| f.mids) > 0.8);
        assert!(settled(&frames, |f| f.treble) > 0.8);
    }

    #[test]
    fn silence_is_silent() {
        let frames = run_samples(std::iter::repeat(0.0).take(SR as usize * 3), SR);
        for f in &frames {
            assert!(f.beat.is_none());
            assert!(f.features.level < 0.01 && f.features.bass < 0.01);
            assert!(f.features.mids < 0.01 && f.features.treble < 0.01);
        }
    }

    #[test]
    fn values_stay_finite_and_in_range_even_for_bad_input() {
        let nasty = (0..SR as usize * 2).map(|i| match i % 5000 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => -1e9,
            _ => ((i as f32 * 12.9898).sin() * 43758.545).fract() * 3.0,
        });
        for f in run_samples(nasty, SR) {
            let v = f.features;
            for x in [v.bass, v.mids, v.treble, v.level] {
                assert!(x.is_finite() && (0.0..=1.0).contains(&x), "{x}");
            }
            if let Some(s) = f.beat {
                assert!((0.25..=1.0).contains(&s));
            }
        }
    }

    #[test]
    fn finds_the_beats_in_a_120_bpm_loop() {
        let frames = run_samples(drum_loop(0, SR as usize * 10, SR), SR);
        let beats = frames.iter().filter(|f| f.beat.is_some()).count();
        // 20 kicks in 10 seconds; the first one may be missed while warming up.
        assert!((18..=21).contains(&beats), "heard {beats} beats");
    }

    #[test]
    fn a_steady_bass_note_is_not_a_beat_train() {
        let frames = run_samples(sine(60.0, 0.5, 6.0, SR), SR);
        // One onset at the start is fine; it must not keep firing.
        let beats = frames.iter().filter(|f| f.beat.is_some()).count();
        assert!(beats <= 2, "heard {beats} beats");
    }

    #[test]
    fn harder_hits_give_stronger_beats() {
        // A hit every second over a quiet bed, soft versus loud.
        let strength = |amp: f32| {
            let hits = (0..SR as usize * 6).map(move |i| {
                let t = i as f32 / SR as f32;
                let since = t % 1.0;
                let bed = (std::f32::consts::TAU * 50.0 * t).sin() * 0.03;
                bed + (std::f32::consts::TAU * 55.0 * since).sin() * (-since * 14.0).exp() * amp
            });
            let beats: Vec<f32> = run_samples(hits, SR).iter().filter_map(|f| f.beat).collect();
            assert!(!beats.is_empty());
            beats.iter().sum::<f32>() / beats.len() as f32
        };
        assert!(strength(0.8) > strength(0.12) + 0.05);
    }

    #[test]
    fn quiet_music_still_reaches_the_full_range() {
        let quiet = drum_loop(0, SR as usize * 4, SR).map(|s| s * 0.05);
        let frames = run_samples(quiet, SR);
        let peak = frames.iter().map(|f| f.features.level).fold(0.0, f32::max);
        assert!(peak > 0.9, "peak level {peak}");
    }

    #[test]
    fn a_quieter_passage_reads_lower_than_a_loud_one() {
        let song = (0..SR as usize * 6).map(|i| {
            let t = i as f32 / SR as f32;
            let amp = if t < 3.0 { 0.4 } else { 0.1 };
            (std::f32::consts::TAU * 200.0 * t).sin() * amp
        });
        let frames = run_samples(song, SR);
        let loud = frames[200].features.level;
        let quiet = frames[frames.len() - 1].features.level;
        assert!(loud > 0.9, "{loud}");
        assert!((0.15..0.4).contains(&quiet), "{quiet}");
    }

    #[test]
    fn the_spectrum_runs_from_low_to_high() {
        let peak = |hz: f32| {
            let frames = run_samples(sine(hz, 0.5, 1.0, SR), SR);
            let s = frames.last().unwrap().features.spectrum;
            (0..SPECTRUM).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap()
        };
        let (low, mid, high) = (peak(80.0), peak(1000.0), peak(8000.0));
        assert!(low < mid && mid < high, "{low} {mid} {high}");
    }

    #[test]
    fn silence_has_a_flat_spectrum() {
        let frames = run_samples(std::iter::repeat(0.0).take(SR as usize), SR);
        assert!(frames.iter().all(|f| f.features.spectrum == [0.0; SPECTRUM]));
    }

    #[test]
    fn a_missing_device_falls_back_to_the_default() {
        let have = vec!["Speakers".to_string(), "Headset".to_string()];
        let pick = |w| pick_device(w, &have, Some("Speakers"));
        assert_eq!(pick(""), Some(("Speakers".into(), false)));
        assert_eq!(pick("Headset"), Some(("Headset".into(), false)));
        assert_eq!(pick("TV"), Some(("Speakers".into(), true)));
        assert_eq!(pick_device("TV", &[], None), None);
    }

    #[test]
    fn old_sound_counts_as_silence() {
        let shared = Shared::default();
        store(&shared.level, 0.8);
        assert_eq!(shared.features(), Features::default());
        shared.heard_at.store(now_ms(), Relaxed);
        assert_eq!(shared.features().level, 0.8);
    }

    #[test]
    fn the_analyser_keeps_a_small_fixed_footprint() {
        // Same tables whether it has heard a second or an hour: no growth.
        let mut a = Analyzer::new(SR);
        let before = a.history.capacity() + a.re.capacity() + a.im.capacity();
        a.process(drum_loop(0, SR as usize * 5, SR), |_| {});
        assert_eq!(before, a.history.capacity() + a.re.capacity() + a.im.capacity());
    }
}
