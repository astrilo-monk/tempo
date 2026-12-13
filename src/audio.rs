//! Listens to what the computer is playing and boils it down to a few numbers.
//!
//! Nothing is recorded or stored: each 10 ms slice of sound is reduced to its
//! bass and treble strength and then thrown away, so this costs almost no memory.
//! The listener only exists while the visualizer is switched on.
//!
//! On Windows it uses WASAPI "loopback" (the same sound you hear). Other systems
//! have no listener yet.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc;
use eframe::egui;
use std::sync::Arc;

/// What the listener last heard. Written by the audio thread, read by the UI.
#[derive(Default)]
pub struct Shared {
    beat_seq: AtomicU32,
    beat_strength: AtomicU32,
    level: AtomicU32,
    high: AtomicU32,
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
    /// How hard the last beat hit, 0.0 to 1.0.
    pub fn beat_strength(&self) -> f32 {
        load(&self.beat_strength)
    }
    /// Overall loudness relative to recent loudness, 0.0 to 1.0.
    pub fn level(&self) -> f32 {
        load(&self.level)
    }
    /// Treble energy relative to recent loudness, 0.0 to 1.0.
    pub fn high(&self) -> f32 {
        load(&self.high)
    }
}

// ---------------------------------------------------------------------------
// Analysis (pure maths, no audio device needed)
// ---------------------------------------------------------------------------

/// One 10 ms summary.
pub struct Frame {
    pub level: f32,
    pub high: f32,
    /// Set when a beat starts in this slice; the value is its strength (0.25 to 1).
    pub beat: Option<f32>,
}

const WINDOW_SECS: f32 = 0.01;
/// Beats closer together than this are treated as one.
const MIN_GAP: f32 = 0.22;
/// Quieter than this is silence, whatever the average says.
const BASS_FLOOR: f32 = 0.004;

pub struct Analyzer {
    low_a: f32,
    mid_a: f32,
    low: f32,
    mid: f32,
    window: usize,
    count: usize,
    e_bass: f32,
    e_high: f32,
    e_all: f32,
    avg_bass: f32,
    prev_bass: f32,
    since_beat: f32,
    reference: f32,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8000) as f32;
        let alpha = |hz: f32| 1.0 - (-std::f32::consts::TAU * hz / sr).exp();
        Self {
            low_a: alpha(150.0),
            mid_a: alpha(2500.0),
            low: 0.0,
            mid: 0.0,
            window: ((sr * WINDOW_SECS) as usize).max(1),
            count: 0,
            e_bass: 0.0,
            e_high: 0.0,
            e_all: 0.0,
            avg_bass: 0.0,
            prev_bass: 0.0,
            since_beat: MIN_GAP,
            reference: 0.02,
        }
    }

    /// Feeds mono samples; `emit` is called once per finished 10 ms slice.
    pub fn process(&mut self, samples: impl Iterator<Item = f32>, mut emit: impl FnMut(Frame)) {
        for x in samples {
            self.low += self.low_a * (x - self.low);
            self.mid += self.mid_a * (x - self.mid);
            let high = x - self.mid;
            self.e_bass += self.low * self.low;
            self.e_high += high * high;
            self.e_all += x * x;
            self.count += 1;
            if self.count >= self.window {
                emit(self.finish_window());
            }
        }
    }

    fn finish_window(&mut self) -> Frame {
        let n = self.count as f32;
        let bass = (self.e_bass / n).sqrt();
        let high = (self.e_high / n).sqrt();
        let all = (self.e_all / n).sqrt();
        self.count = 0;
        self.e_bass = 0.0;
        self.e_high = 0.0;
        self.e_all = 0.0;

        // A slowly fading "loudest recently" mark, so quiet and loud songs both
        // fill the 0..1 range.
        self.reference = (self.reference * 0.9997).max(all).max(0.02);

        self.since_beat += WINDOW_SECS;
        if self.avg_bass == 0.0 {
            self.avg_bass = bass;
        }
        let onset = bass > self.avg_bass * 1.6 + BASS_FLOOR && bass >= self.prev_bass;
        let beat = if onset && self.since_beat >= MIN_GAP {
            self.since_beat = 0.0;
            Some(((bass / self.avg_bass.max(1e-4) - 1.0) / 4.0).clamp(0.25, 1.0))
        } else {
            None
        };
        self.avg_bass += (bass - self.avg_bass) * 0.02;
        self.prev_bass = bass;

        Frame {
            level: (all / self.reference).clamp(0.0, 1.0),
            high: (high / self.reference).clamp(0.0, 1.0),
            beat,
        }
    }
}

// ---------------------------------------------------------------------------
// The listener
// ---------------------------------------------------------------------------

/// Publishes analysis results and wakes the window when a beat arrives, so the
/// app does no polling while it is quiet.
#[derive(Clone)]
struct Sink {
    shared: Arc<Shared>,
    ctx: egui::Context,
}

impl Sink {
    fn publish(&self, f: Frame) {
        store(&self.shared.level, f.level);
        store(&self.shared.high, f.high);
        if let Some(strength) = f.beat {
            store(&self.shared.beat_strength, strength);
            self.shared.beat_seq.fetch_add(1, Relaxed);
            self.ctx.request_repaint();
        }
    }
}

/// A running listener. Dropping it stops listening and frees everything.
pub struct Capture {
    pub shared: Arc<Shared>,
    stop: Option<mpsc::Sender<()>>,
}

impl Capture {
    pub fn start(ctx: egui::Context) -> Result<Capture, String> {
        let shared = Arc::new(Shared::default());
        let sink = Sink { shared: shared.clone(), ctx };
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("tempo-audio".into())
            .stack_size(256 * 1024)
            .spawn(move || run(sink, stop_rx, ready_tx))
            .map_err(|e| format!("Couldn't start the sound listener: {e}"))?;
        match ready_rx.recv_timeout(std::time::Duration::from_secs(4)) {
            Ok(Ok(())) => Ok(Capture { shared, stop: Some(stop_tx) }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("The sound listener didn't start.".into()),
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Closing the channel tells the thread to let go of the audio device.
        self.stop.take();
    }
}

#[cfg(windows)]
fn run(sink: Sink, stop: mpsc::Receiver<()>, ready: mpsc::Sender<Result<(), String>>) {
    match open_loopback(sink) {
        Ok(stream) => {
            let _ = ready.send(Ok(()));
            // Sleep until the Capture is dropped. The stream keeps running meanwhile.
            let _ = stop.recv();
            drop(stream);
        }
        Err(e) => {
            let _ = ready.send(Err(e));
        }
    }
}

#[cfg(windows)]
fn open_loopback(sink: Sink) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;

    let host = cpal::default_host();
    // Listening to an *output* device captures what it is playing (loopback).
    let device = host
        .default_output_device()
        .ok_or("No sound output device was found.")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Couldn't read the sound device settings: {e}"))?;
    let config = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config, sink),
        SampleFormat::I16 => build::<i16>(&device, config, sink),
        SampleFormat::I32 => build::<i32>(&device, config, sink),
        other => Err(format!("Unsupported sound format: {other:?}")),
    }?;
    stream.play().map_err(|e| format!("Couldn't start listening: {e}"))?;
    Ok(stream)
}

#[cfg(windows)]
fn build<T>(device: &cpal::Device, config: cpal::StreamConfig, sink: Sink) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + Send + 'static,
    f32: cpal::FromSample<T>,
{
    use cpal::traits::DeviceTrait;
    use cpal::Sample;

    let channels = config.channels.max(1) as usize;
    let mut analyzer = Analyzer::new(config.sample_rate);
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                let mono = data.chunks(channels).map(|frame| {
                    frame.iter().map(|s| (*s).to_sample::<f32>()).sum::<f32>() / channels as f32
                });
                analyzer.process(mono, |f| sink.publish(f));
            },
            |e| eprintln!("sound listener: {e}"),
            None,
        )
        .map_err(|e| format!("Couldn't listen to the sound output: {e}"))
}

/// Only for trying the visuals on systems without a listener: set
/// `TEMPO_FAKE_AUDIO=1` and a made-up 120 BPM drum loop plays into the analyser.
#[cfg(not(windows))]
fn run(sink: Sink, stop: mpsc::Receiver<()>, ready: mpsc::Sender<Result<(), String>>) {
    if std::env::var_os("TEMPO_FAKE_AUDIO").is_none() {
        let _ = ready.send(Err("Sound-reactive visuals need Windows for now.".into()));
        return;
    }
    let _ = ready.send(Ok(()));
    let sr = 48_000u32;
    let mut analyzer = Analyzer::new(sr);
    let block = (sr / 100) as usize;
    let mut t = 0usize;
    let start = std::time::Instant::now();
    let mut n = 0u32;
    loop {
        match stop.try_recv() {
            Err(mpsc::TryRecvError::Disconnected) => return,
            _ => {}
        }
        analyzer.process(drum_loop(t, block, sr), |f| sink.publish(f));
        t += block;
        n += 1;
        let due = std::time::Duration::from_millis(10 * n as u64);
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
    }
}

/// A kick every half second plus a little hi-hat noise.
#[cfg(any(not(windows), test))]
pub fn drum_loop(start: usize, len: usize, sr: u32) -> impl Iterator<Item = f32> {
    (start..start + len).map(move |i| {
        let t = i as f32 / sr as f32;
        let since_kick = t % 0.5;
        let kick = (std::f32::consts::TAU * 55.0 * since_kick).sin() * (-since_kick * 14.0).exp() * 0.8;
        let since_hat = (t + 0.25) % 0.5;
        // Cheap deterministic "noise".
        let noise = ((i as f32 * 12.9898).sin() * 43758.545).fract() * 2.0 - 1.0;
        let hat = noise * (-since_hat * 60.0).exp() * 0.15;
        kick + hat
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_samples(samples: impl Iterator<Item = f32>, sr: u32) -> Vec<Frame> {
        let mut a = Analyzer::new(sr);
        let mut out = Vec::new();
        a.process(samples, |f| out.push(f));
        out
    }

    #[test]
    fn finds_the_beats_in_a_120_bpm_loop() {
        let sr = 48_000;
        let frames = run_samples(drum_loop(0, sr as usize * 10, sr), sr);
        let beats = frames.iter().filter(|f| f.beat.is_some()).count();
        // 20 kicks in 10 seconds; the first one may be missed while warming up.
        assert!((18..=21).contains(&beats), "heard {beats} beats");
    }

    #[test]
    fn silence_has_no_beats_and_no_level() {
        let frames = run_samples(std::iter::repeat(0.0).take(48_000 * 3), 48_000);
        assert!(frames.iter().all(|f| f.beat.is_none()));
        assert!(frames.iter().all(|f| f.level < 0.01));
    }

    #[test]
    fn a_steady_bass_note_is_not_a_beat_train() {
        let sr = 48_000u32;
        let tone = (0..sr as usize * 6).map(|i| (std::f32::consts::TAU * 60.0 * i as f32 / sr as f32).sin() * 0.5);
        let frames = run_samples(tone, sr);
        // One onset at the start is fine; it must not keep firing.
        let beats = frames.iter().filter(|f| f.beat.is_some()).count();
        assert!(beats <= 2, "heard {beats} beats");
    }

    #[test]
    fn quiet_music_still_reaches_the_full_range() {
        let sr = 48_000;
        let quiet = drum_loop(0, sr as usize * 4, sr).map(|s| s * 0.05);
        let frames = run_samples(quiet, sr);
        let peak = frames.iter().map(|f| f.level).fold(0.0, f32::max);
        assert!(peak > 0.9, "peak level {peak}");
    }

    #[test]
    fn strengths_stay_in_range() {
        let sr = 48_000;
        let frames = run_samples(drum_loop(0, sr as usize * 5, sr), sr);
        for s in frames.iter().filter_map(|f| f.beat) {
            assert!((0.25..=1.0).contains(&s));
        }
    }
}
