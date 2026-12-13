//! The "sound ripple" background.
//!
//! One main wave sits in the middle of the window and follows the music all the
//! time: bass sets its size, mids bend its shape, treble adds fine shimmer, and
//! loudness sets how bright it is. Strong beats also send softer rings spreading
//! outwards, like a drop in water.
//!
//! It can be drawn as ASCII characters (the default) or as smooth lines. Both
//! draw the same wave.
//!
//! Memory use is a few floats and at most `MAX_RINGS` small structs. The picture
//! is drawn straight to the screen each frame and never stored. When it is
//! switched off the listener is dropped, so it costs nothing, and when the music
//! stops the animation settles and the window stops redrawing.

use crate::audio::{Capture, Features};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

/// Four neon colours that look nothing like the app's normal blue/green/red.
pub const COLORS: [(&str, [u8; 3]); 4] = [
    ("Plasma", [255, 46, 196]),
    ("Acid", [198, 255, 0]),
    ("Glacier", [0, 255, 200]),
    ("Ultraviolet", [168, 85, 255]),
];

const MAX_RINGS: usize = 10;
/// How long a ring lives, in seconds.
const RING_LIFE: f32 = 2.4;
/// Longest time step the animation will take at once (a stalled frame).
const MAX_DT: f32 = 0.1;
/// Below this loudness (and with nothing moving) the animation is settled.
const IDLE_LEVEL: f32 = 0.015;
/// Redraw interval while animating (about 30 fps; motion is time-based, so the
/// speed does not depend on this).
const FRAME: Duration = Duration::from_millis(33);

/// (attack, release) time constants in seconds: quick to rise, slow to fall.
const BASS_T: (f32, f32) = (0.03, 0.30);
const MIDS_T: (f32, f32) = (0.05, 0.35);
const TREBLE_T: (f32, f32) = (0.03, 0.20);
const LEVEL_T: (f32, f32) = (0.05, 0.50);

const CELL: Vec2 = Vec2::new(11.0, 19.0);
const GLYPHS: [&str; 6] = [".", ":", "+", "o", "O", "@"];
/// Opacity of each ASCII brightness step. Kept low so text on top stays readable.
const ALPHA: [u8; 6] = [24, 45, 70, 95, 115, 135];

/// Moves `current` towards `target` over time. Rises with the attack constant
/// and falls with the release constant. Gives the same result however the time
/// is split into frames.
fn follow(current: f32, target: f32, dt: f32, (attack, release): (f32, f32)) -> f32 {
    let tau = if target > current { attack } else { release };
    current + (target - current) * (1.0 - (-dt / tau).exp())
}

struct Ring {
    /// Time (on the visualizer's clock) when it starts; slightly in the future
    /// for the delayed second ring.
    born: f32,
    strength: f32,
    /// How big the main wave was when it was born, as a fraction of the window's
    /// short side.
    start: f32,
    mids: f32,
    treble: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Off,
    Unavailable(String),
    Quiet,
    Hearing,
}

#[derive(Default)]
pub struct Visualizer {
    capture: Option<Capture>,
    error: Option<String>,
    seen_beats: u32,
    last_tick: Option<Instant>,
    /// The visualizer's own clock, in seconds.
    time: f32,
    // Smoothed audio features.
    bass: f32,
    mids: f32,
    treble: f32,
    level: f32,
    /// A short push on the main wave when a beat hits; fades quickly.
    impulse: f32,
    /// Slowly turning phases that give the wave its drifting shape.
    phase: [f32; 3],
    rings: Vec<Ring>,
}

/// One wave ready to draw.
struct Wave {
    radius: f32,
    thickness: f32,
    weight: f32,
    mids: f32,
    treble: f32,
}

impl Wave {
    /// The most the edge can move away from `radius`.
    fn reach(&self, short: f32) -> f32 {
        self.radius * 0.11 * self.mids + 0.010 * short * self.treble
    }
}

/// Radius of the wave edge at angle `theta`. Mids bend it gently, treble adds
/// fine ripples. `short` is the window's short side in pixels.
fn edge(radius: f32, theta: f32, mids: f32, treble: f32, phase: [f32; 3], short: f32) -> f32 {
    radius * (1.0 + 0.07 * mids * (3.0 * theta + phase[0]).sin() + 0.04 * mids * (5.0 * theta + phase[1]).sin())
        + 0.010 * short * treble * (13.0 * theta + phase[2]).sin()
}

impl Visualizer {
    /// Starts or stops listening to match the setting.
    pub fn sync(&mut self, wanted: bool, ctx: &egui::Context) {
        if !wanted {
            if self.capture.is_some() || self.error.is_some() || self.time > 0.0 {
                *self = Self::default();
            }
            return;
        }
        if self.capture.is_none() && self.error.is_none() {
            match Capture::start(ctx.clone()) {
                Ok(c) => self.capture = Some(c),
                Err(e) => self.error = Some(e),
            }
        }
    }

    /// Advances the animation by the time since the last call.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let dt = self.last_tick.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0);
        self.last_tick = Some(now);
        let (features, beat) = match &self.capture {
            Some(c) => {
                let seq = c.shared.beat_seq();
                let beat = (seq != self.seen_beats).then(|| c.shared.beat_strength());
                self.seen_beats = seq;
                (c.shared.features(), beat)
            }
            None => (Features::default(), None),
        };
        self.update(dt, features, beat);
    }

    /// The animation step, separate from the clock so it can be tested.
    fn update(&mut self, dt: f32, f: Features, beat: Option<f32>) {
        let dt = dt.clamp(0.0, MAX_DT);
        self.time += dt;
        self.bass = follow(self.bass, f.bass.clamp(0.0, 1.0), dt, BASS_T);
        self.mids = follow(self.mids, f.mids.clamp(0.0, 1.0), dt, MIDS_T);
        self.treble = follow(self.treble, f.treble.clamp(0.0, 1.0), dt, TREBLE_T);
        self.level = follow(self.level, f.level.clamp(0.0, 1.0), dt, LEVEL_T);
        self.impulse *= (-dt / 0.25).exp();

        // Louder mids turn the shape faster; treble ripples run quickly.
        self.phase[0] = (self.phase[0] + dt * (0.5 + 1.2 * self.mids)) % TAU;
        self.phase[1] = (self.phase[1] - dt * (0.7 + 1.0 * self.mids)).rem_euclid(TAU);
        self.phase[2] = (self.phase[2] + dt * (6.0 + 10.0 * self.treble)) % TAU;

        if let Some(s) = beat {
            let s = s.clamp(0.25, 1.0);
            self.impulse = self.impulse.max(s);
            let start = self.main_radius_fraction();
            self.push_ring(Ring { born: self.time, strength: s, start, mids: self.mids, treble: self.treble });
            if s > 0.6 {
                // A strong hit sends a second, softer ring just behind the first.
                self.push_ring(Ring { born: self.time + 0.12, strength: s * 0.6, start, mids: self.mids, treble: self.treble });
            }
        }
        let now = self.time;
        self.rings.retain(|r| now - r.born < RING_LIFE);
    }

    fn push_ring(&mut self, ring: Ring) {
        if self.rings.len() >= MAX_RINGS {
            self.rings.remove(0);
        }
        self.rings.push(ring);
    }

    /// Size of the main wave as a fraction of the window's short side.
    fn main_radius_fraction(&self) -> f32 {
        0.12 + 0.20 * self.bass + 0.08 * self.impulse
    }

    /// Where a ring is and how faded it is, or `None` if it hasn't started.
    fn ring_state(&self, ring: &Ring, short: f32, half_diagonal: f32) -> Option<(f32, f32)> {
        let age = self.time - ring.born;
        if age < 0.0 {
            return None;
        }
        let u = (age / RING_LIFE).clamp(0.0, 1.0);
        let start = ring.start * short;
        let reach = (half_diagonal - start).max(0.0) * 0.9;
        Some((start + reach * (1.0 - (1.0 - u) * (1.0 - u)), (1.0 - u).powf(1.3)))
    }

    /// True while something is moving, so the window keeps redrawing.
    pub fn animating(&self) -> bool {
        self.level > IDLE_LEVEL || self.impulse > 0.02 || !self.rings.is_empty()
    }

    pub fn next_wake(&self) -> Option<Duration> {
        self.animating().then_some(FRAME)
    }

    pub fn status(&self) -> Status {
        if let Some(e) = &self.error {
            return Status::Unavailable(e.clone());
        }
        match &self.capture {
            None => Status::Off,
            Some(c) if c.shared.features().level > 0.05 => Status::Hearing,
            Some(_) => Status::Quiet,
        }
    }

    fn waves(&self, rect: Rect) -> Vec<Wave> {
        let short = rect.width().min(rect.height());
        let half_diagonal = 0.5 * rect.size().length();
        let mut waves = Vec::with_capacity(self.rings.len() + 1);
        for ring in &self.rings {
            if let Some((radius, fade)) = self.ring_state(ring, short, half_diagonal) {
                waves.push(Wave {
                    radius,
                    thickness: 16.0 + 14.0 * ring.strength,
                    weight: (0.45 + 0.55 * ring.strength) * fade,
                    mids: ring.mids * fade,
                    treble: ring.treble * fade,
                });
            }
        }
        // The main wave goes last so it is drawn on top.
        waves.push(Wave {
            radius: self.main_radius_fraction() * short,
            thickness: 20.0,
            weight: (0.30 + 0.70 * self.level).clamp(0.0, 1.0) * (self.level / (IDLE_LEVEL * 4.0)).min(1.0),
            mids: self.mids,
            treble: self.treble,
        });
        waves
    }

    /// Draws the wave behind everything else in `rect`.
    pub fn paint(&self, painter: &Painter, rect: Rect, color: usize, dark: bool, smooth: bool) {
        if !self.animating() {
            return;
        }
        let painter = painter.with_clip_rect(rect);
        let [mut r, mut g, mut b] = COLORS[color.min(COLORS.len() - 1)].1;
        if !dark {
            // Neon on white needs to be darker to show up.
            (r, g, b) = ((r as f32 * 0.7) as u8, (g as f32 * 0.7) as u8, (b as f32 * 0.7) as u8);
        }
        let waves = self.waves(rect);
        if smooth {
            self.paint_smooth(&painter, rect, [r, g, b], &waves);
        } else {
            self.paint_ascii(&painter, rect, [r, g, b], &waves);
        }
    }

    fn paint_smooth(&self, painter: &Painter, rect: Rect, [r, g, b]: [u8; 3], waves: &[Wave]) {
        let short = rect.width().min(rect.height());
        let center = rect.center();
        let last = waves.len() - 1;
        for (n, w) in waves.iter().enumerate() {
            if w.weight < 0.01 {
                continue;
            }
            // The main wave (always last) gets more points and a soft glow;
            // the fading rings stay simple, which keeps drawing cheap.
            let main = n == last;
            let count = if main { 120 } else { 72 };
            let points: Vec<Pos2> = (0..count)
                .map(|i| {
                    let theta = i as f32 / count as f32 * TAU;
                    let radius = edge(w.radius, theta, w.mids, w.treble, self.phase, short);
                    center + Vec2::new(theta.cos(), theta.sin()) * radius
                })
                .collect();
            let alpha = |a: f32| (a * w.weight).clamp(0.0, 255.0) as u8;
            if main {
                painter.add(Shape::closed_line(
                    points.clone(),
                    Stroke::new(8.0, Color32::from_rgba_unmultiplied(r, g, b, alpha(40.0))),
                ));
            }
            painter.add(Shape::closed_line(
                points,
                Stroke::new(if main { 1.8 } else { 1.3 }, Color32::from_rgba_unmultiplied(r, g, b, alpha(170.0))),
            ));
        }
    }

    fn paint_ascii(&self, painter: &Painter, rect: Rect, [r, g, b]: [u8; 3], waves: &[Wave]) {
        let short = rect.width().min(rect.height());
        let font = FontId::monospace(14.0);
        let center = rect.center();
        let cols = (rect.width() / CELL.x) as usize;
        let rows = (rect.height() / CELL.y) as usize;
        for row in 0..rows {
            for col in 0..cols {
                let pos = rect.min + Vec2::new((col as f32 + 0.5) * CELL.x, (row as f32 + 0.5) * CELL.y);
                let d = pos - center;
                let dist = d.length();
                let mut best = 0.0_f32;
                for w in waves {
                    // Skip cells that can't be near this wave without the costly angle maths.
                    if (dist - w.radius).abs() > w.thickness + w.reach(short) {
                        continue;
                    }
                    let theta = d.y.atan2(d.x).rem_euclid(TAU);
                    let wave_edge = edge(w.radius, theta, w.mids, w.treble, self.phase, short);
                    let off = (dist - wave_edge).abs() / w.thickness;
                    if off < 1.0 {
                        best = best.max((1.0_f32 - off).powf(1.4) * w.weight);
                    }
                }
                let step = (best * GLYPHS.len() as f32).ceil() as usize;
                if step == 0 {
                    continue;
                }
                let i = step.min(GLYPHS.len()) - 1;
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    GLYPHS[i],
                    font.clone(),
                    Color32::from_rgba_unmultiplied(r, g, b, ALPHA[i]),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loud(bass: f32) -> Features {
        Features { bass, mids: 0.5, treble: 0.3, level: 0.8 }
    }

    /// Runs the animation for `secs` at `fps` with constant input.
    fn run(v: &mut Visualizer, secs: f32, fps: f32, f: Features) {
        for _ in 0..(secs * fps) as usize {
            v.update(1.0 / fps, f, None);
        }
    }

    #[test]
    fn four_distinct_colours() {
        assert_eq!(COLORS.len(), 4);
        for (i, a) in COLORS.iter().enumerate() {
            for b in COLORS.iter().skip(i + 1) {
                assert_ne!(a.1, b.1);
                assert_ne!(a.0, b.0);
            }
        }
    }

    #[test]
    fn off_means_no_listener_and_no_animation() {
        let ctx = egui::Context::default();
        let mut v = Visualizer::default();
        v.sync(false, &ctx);
        assert_eq!(v.status(), Status::Off);
        assert!(!v.animating());
        assert!(v.next_wake().is_none());
    }

    #[test]
    fn smoothing_gives_the_same_result_at_any_frame_rate() {
        let (mut a, mut b) = (Visualizer::default(), Visualizer::default());
        run(&mut a, 1.0, 30.0, loud(0.9));
        run(&mut b, 1.0, 144.0, loud(0.9));
        assert!((a.bass - b.bass).abs() < 0.005, "{} vs {}", a.bass, b.bass);
        assert!((a.level - b.level).abs() < 0.005);
        assert!((a.time - b.time).abs() < 0.001);
    }

    #[test]
    fn values_rise_fast_and_fall_slowly() {
        let mut v = Visualizer::default();
        run(&mut v, 0.1, 60.0, loud(1.0));
        let risen = v.bass;
        assert!(risen > 0.9, "rose to {risen}");
        run(&mut v, 0.1, 60.0, Features::default());
        assert!(v.bass > 0.6, "fell too fast: {}", v.bass);
        assert!(v.bass < risen);
    }

    #[test]
    fn bass_makes_the_main_wave_bigger() {
        let (mut quiet, mut thumping) = (Visualizer::default(), Visualizer::default());
        run(&mut quiet, 1.0, 60.0, loud(0.1));
        run(&mut thumping, 1.0, 60.0, loud(1.0));
        assert!(thumping.main_radius_fraction() > quiet.main_radius_fraction() + 0.1);
    }

    #[test]
    fn rings_never_exceed_the_limit() {
        let mut v = Visualizer::default();
        for _ in 0..200 {
            v.update(0.016, loud(0.8), Some(1.0));
            assert!(v.rings.len() <= MAX_RINGS);
        }
    }

    #[test]
    fn strong_beats_send_two_rings_and_weak_ones_one() {
        let (mut strong, mut weak) = (Visualizer::default(), Visualizer::default());
        strong.update(0.016, loud(0.5), Some(1.0));
        weak.update(0.016, loud(0.5), Some(0.3));
        assert_eq!(strong.rings.len(), 2);
        assert_eq!(weak.rings.len(), 1);
    }

    #[test]
    fn rings_expire_and_the_animation_settles() {
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.8), Some(1.0));
        assert!(v.animating());
        run(&mut v, 5.0, 60.0, Features::default());
        assert!(v.rings.is_empty());
        assert!(!v.animating());
        assert!(v.next_wake().is_none(), "no redraws once settled");
    }

    #[test]
    fn rings_spread_outwards_and_fade() {
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.5), Some(0.5));
        let (short, half_diag) = (600.0, 550.0);
        let mut last = (0.0, 1.1);
        for _ in 0..100 {
            v.update(0.016, loud(0.5), None);
            if let Some(ring) = v.rings.first() {
                let (radius, fade) = v.ring_state(ring, short, half_diag).unwrap();
                assert!(radius >= last.0, "ring moved inwards");
                assert!(fade <= last.1, "ring got brighter");
                last = (radius, fade);
            }
        }
        assert!(last.0 > short * 0.2);
    }

    #[test]
    fn the_wave_edge_stays_finite_and_within_its_bound() {
        for i in 0..2000 {
            let f = |k: u32| ((i * 31 + k as usize * 17) % 101) as f32 / 100.0;
            let (mids, treble) = (f(1), f(2));
            let phase = [f(3) * TAU, f(4) * TAU, f(5) * TAU];
            let theta = f(6) * TAU;
            let w = Wave { radius: 50.0 + f(7) * 300.0, thickness: 20.0, weight: 1.0, mids, treble };
            let e = edge(w.radius, theta, mids, treble, phase, 600.0);
            assert!(e.is_finite());
            assert!((e - w.radius).abs() <= w.reach(600.0) + 1e-3);
        }
    }

    #[test]
    fn bad_input_cannot_break_the_animation() {
        let mut v = Visualizer::default();
        let nasty = Features { bass: 5.0, mids: -3.0, treble: 1e9, level: 2.0 };
        for _ in 0..100 {
            v.update(1000.0, nasty, Some(50.0));
        }
        for x in [v.bass, v.mids, v.treble, v.level, v.impulse, v.time] {
            assert!(x.is_finite());
        }
        assert!(v.bass <= 1.0 && v.mids >= 0.0 && v.level <= 1.0);
    }

    #[test]
    fn both_styles_draw_without_panicking() {
        let ctx = egui::Context::default();
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.8), Some(1.0));
        run(&mut v, 0.3, 60.0, loud(0.8));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
            v.paint(ui.painter(), rect, 0, true, false);
            v.paint(ui.painter(), rect, 3, false, true);
        });
        output.textures_delta.clear();
    }
}
