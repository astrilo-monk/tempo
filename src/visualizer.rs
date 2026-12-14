//! The "sound ripple" background.
//!
//! One main wave sits in the middle of the window (or around the Pomodoro ring)
//! and follows the music all the time. Its outline is shaped by the sound's
//! spectrum, low notes at the bottom and high notes at the top, bass sets its
//! size and loudness how bright it is. Strong beats also send rings spreading
//! outwards, like a drop in water, each keeping the shape of the moment.
//!
//! It can be drawn as a soft glow (the default), plain lines or ASCII
//! characters. All three draw the same wave.
//!
//! Memory use is a few floats and at most `MAX_RINGS` small structs. The picture
//! is drawn straight to the screen each frame and never stored. When it is
//! switched off the listener is dropped, so it costs nothing, and when the music
//! stops the animation settles and the window stops redrawing.

use crate::audio::{Capture, Features, SPECTRUM, Source};
use crate::style::{Ascii, Look, Quality, Style};
use eframe::egui::epaint::{Mesh, PathStroke};
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

const MAX_RINGS: usize = 10;
/// How long a ring lives, in seconds.
const RING_LIFE: f32 = 2.0;
/// Longest time step the animation will take at once (a stalled frame).
const MAX_DT: f32 = 0.1;
/// Below this loudness (and with nothing moving) the animation is settled.
const IDLE_LEVEL: f32 = 0.015;
/// Redraw intervals. Motion is time-based, so the speed does not depend on
/// them; `Quality` can only make them longer. ASCII moves in whole cells and
/// needs fewer frames.
const FRAME_SMOOTH: Duration = Duration::from_millis(16);
const FRAME_ASCII: Duration = Duration::from_millis(33);

/// (attack, release) time constants in seconds: quick to rise, slow to fall.
const BASS_T: (f32, f32) = (0.03, 0.30);
const MIDS_T: (f32, f32) = (0.05, 0.35);
const TREBLE_T: (f32, f32) = (0.03, 0.20);
const LEVEL_T: (f32, f32) = (0.05, 0.50);
const SPECTRUM_T: (f32, f32) = (0.025, 0.22);

/// Opacity of each ASCII brightness step. Kept low so text on top stays readable.
const ALPHA: [u8; 6] = [24, 45, 70, 95, 115, 135];
/// Redraw interval for the ambient style, which moves slowly.
const FRAME_AMBIENT: Duration = Duration::from_millis(50);
/// Attack and release of the ambient style's loudness: gentle both ways.
const CALM_T: (f32, f32) = (0.8, 1.6);
/// The same for its spectrum: the shape moves with the music, never jumps.
const DRIFT_T: (f32, f32) = (0.25, 0.9);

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
    spectrum: [f32; SPECTRUM],
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Off,
    Unavailable(String),
    /// "Only my apps" is chosen but none is ticked.
    NoApps,
    /// Listening, nothing heard. Carries the reason when one is known.
    Quiet(Option<String>),
    /// The app being followed, when listening to chosen apps.
    Hearing(Option<String>),
}

#[derive(Default)]
pub struct Visualizer {
    capture: Option<Capture>,
    error: Option<String>,
    /// What the listener was last asked for.
    source: Source,
    look: Look,
    quality: Quality,
    /// Nothing of it can be seen (window minimised, or a screen without it).
    hidden: bool,
    seen_beats: u32,
    last_tick: Option<Instant>,
    /// The visualizer's own clock, in seconds.
    time: f32,
    // Smoothed audio features.
    bass: f32,
    mids: f32,
    treble: f32,
    level: f32,
    /// A very slowly changing loudness, for the ambient style.
    calm: f32,
    /// A slowly changing spectrum, for the ambient style.
    drift: [f32; SPECTRUM],
    spectrum: [f32; SPECTRUM],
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
    spectrum: [f32; SPECTRUM],
}

impl Wave {
    /// The furthest a spectrum peak pushes the edge out.
    fn bump(&self, short: f32) -> f32 {
        (self.radius * 0.35).min(0.09 * short)
    }

    /// The most the edge can move away from `radius`.
    fn reach(&self, short: f32) -> f32 {
        let tallest = self.spectrum.iter().copied().fold(0.0, f32::max);
        self.bump(short) * tallest + self.radius * 0.07 * self.mids + 0.006 * short * self.treble
    }
}

/// Where angle `theta` sits between the bottom of the wave (0, low notes) and
/// the top (1, high notes). Both sides mirror each other.
fn height_of(theta: f32) -> f32 {
    let from_bottom = (theta - PI / 2.0 + PI).rem_euclid(TAU) - PI;
    (from_bottom.abs() / PI).clamp(0.0, 1.0)
}

/// Radius of the wave edge at angle `theta`. The spectrum pushes it out, mids
/// bend it gently, treble adds fine ripples. `short` is the window's short side.
fn edge(w: &Wave, theta: f32, phase: [f32; 3], short: f32) -> f32 {
    let at = height_of(theta) * (SPECTRUM - 1) as f32;
    let i = (at as usize).min(SPECTRUM - 2);
    let t = at - i as f32;
    let t = t * t * (3.0 - 2.0 * t);
    let energy = w.spectrum[i] + (w.spectrum[i + 1] - w.spectrum[i]) * t;
    w.radius
        + w.bump(short) * energy
        + w.radius * w.mids * (0.045 * (3.0 * theta + phase[0]).sin() + 0.025 * (5.0 * theta + phase[1]).sin())
        + 0.006 * short * w.treble * (13.0 * theta + phase[2]).sin()
}

/// Smooths neighbouring spectrum points so the outline has no spikes.
fn soften(s: &[f32; SPECTRUM]) -> [f32; SPECTRUM] {
    std::array::from_fn(|i| {
        0.25 * s[i.saturating_sub(1)] + 0.5 * s[i] + 0.25 * s[(i + 1).min(SPECTRUM - 1)]
    })
}

impl Visualizer {
    /// Starts, stops or retunes listening to match the settings.
    pub fn sync(&mut self, wanted: bool, source: &Source, look: Look, quality: Quality, ctx: &egui::Context) {
        if !wanted {
            if self.capture.is_some() || self.error.is_some() || self.time > 0.0 {
                *self = Self::default();
            }
            return;
        }
        self.look = look;
        self.quality = quality;
        if *source != self.source {
            let both_apps = matches!((&self.source, source), (Source::Apps(_), Source::Apps(_)));
            match (&self.capture, source) {
                // Same kind of listener: just hand it the new list.
                (Some(c), Source::Apps(apps)) if both_apps && !apps.is_empty() => c.set_apps(apps.clone()),
                _ => self.capture = None,
            }
            self.error = None;
            self.source = source.clone();
        }
        if matches!(source, Source::Apps(apps) if apps.is_empty()) {
            self.capture = None;
            return;
        }
        if let Some(e) = self.capture.as_mut().and_then(Capture::failure) {
            self.capture = None;
            self.error = Some(e);
        }
        if self.capture.is_none() && self.error.is_none() {
            match Capture::start(ctx.clone(), source) {
                Ok(c) => {
                    self.seen_beats = 0;
                    c.shared.set_paused(self.hidden);
                    self.capture = Some(c);
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    /// Stops analysing and animating while none of it can be seen.
    pub fn set_hidden(&mut self, hidden: bool) {
        if hidden == self.hidden {
            return;
        }
        self.hidden = hidden;
        if let Some(c) = &self.capture {
            c.shared.set_paused(hidden);
            self.seen_beats = c.shared.beat_seq();
        }
        if hidden {
            (self.bass, self.mids, self.treble, self.level) = (0.0, 0.0, 0.0, 0.0);
            (self.calm, self.impulse, self.spectrum) = (0.0, 0.0, [0.0; SPECTRUM]);
            self.drift = [0.0; SPECTRUM];
            self.rings.clear();
            self.last_tick = None;
        }
    }

    /// Why a chosen app can't be heard, if the listener reported it.
    pub fn problem(&self) -> Option<String> {
        self.capture.as_ref().and_then(|c| c.shared.problem())
    }

    /// The output device being heard, when listening to all sound.
    pub fn device(&self) -> Option<String> {
        self.capture.as_ref().and_then(|c| c.shared.device())
    }

    /// Advances the animation by the time since the last call.
    pub fn tick(&mut self) {
        if self.hidden {
            return;
        }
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
        self.calm = follow(self.calm, f.level.clamp(0.0, 1.0), dt, CALM_T);
        for (now, target) in self.spectrum.iter_mut().zip(f.spectrum) {
            *now = follow(*now, target.clamp(0.0, 1.0), dt, SPECTRUM_T);
        }
        for (slow, target) in self.drift.iter_mut().zip(f.spectrum) {
            *slow = follow(*slow, target.clamp(0.0, 1.0), dt, DRIFT_T);
        }
        self.impulse *= (-dt / 0.25).exp();

        // Louder mids turn the shape faster; treble ripples run quickly.
        self.phase[0] = (self.phase[0] + dt * (0.5 + 1.2 * self.mids)) % TAU;
        self.phase[1] = (self.phase[1] - dt * (0.7 + 1.0 * self.mids)).rem_euclid(TAU);
        self.phase[2] = (self.phase[2] + dt * (6.0 + 10.0 * self.treble)) % TAU;

        if let Some(s) = beat {
            let s = s.clamp(0.25, 1.0);
            self.impulse = self.impulse.max(s);
            let start = self.main_radius_fraction();
            let (mids, treble, spectrum) = (self.mids, self.treble, soften(&self.spectrum));
            self.push_ring(Ring { born: self.time, strength: s, start, mids, treble, spectrum });
            if s > 0.8 {
                // A strong hit sends a second, softer ring just behind the first.
                self.push_ring(Ring { born: self.time + 0.12, strength: s * 0.6, start, mids, treble, spectrum });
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
        0.13 + 0.15 * self.bass + 0.06 * self.impulse
    }

    /// Where a ring is and how faded it is, or `None` if it hasn't started.
    /// `inner` is the smallest radius a ring may start from.
    fn ring_state(&self, ring: &Ring, short: f32, inner: f32, half_diagonal: f32) -> Option<(f32, f32)> {
        let age = self.time - ring.born;
        if age < 0.0 {
            return None;
        }
        let u = (age / RING_LIFE).clamp(0.0, 1.0);
        let start = (ring.start * short).max(inner);
        let reach = (half_diagonal - start).max(0.0) * 0.9;
        Some((start + reach * (1.0 - (1.0 - u) * (1.0 - u)), (1.0 - u).powf(1.8)))
    }

    /// True while something is moving, so the window keeps redrawing.
    pub fn animating(&self) -> bool {
        (self.look == Look::Ambient && self.calm > IDLE_LEVEL)
            || self.level > IDLE_LEVEL || self.impulse > 0.02 || !self.rings.is_empty()
    }

    pub fn next_wake(&self) -> Option<Duration> {
        let frame = match self.look {
            Look::Ascii => FRAME_ASCII,
            Look::Ambient => FRAME_AMBIENT,
            _ => FRAME_SMOOTH,
        };
        (!self.hidden && self.animating()).then_some(frame.max(self.quality.frame()))
    }

    pub fn status(&self) -> Status {
        if let Some(e) = &self.error {
            return Status::Unavailable(e.clone());
        }
        match &self.capture {
            None if matches!(&self.source, Source::Apps(a) if a.is_empty()) => Status::NoApps,
            None => Status::Off,
            Some(c) if c.shared.features().level > 0.05 => Status::Hearing(c.shared.following()),
            Some(c) => Status::Quiet(c.shared.problem()),
        }
    }

    /// `around` is the radius of a circle the wave should wrap, such as the
    /// timer ring.
    fn waves(&self, rect: Rect, around: Option<f32>) -> Vec<Wave> {
        let short = rect.width().min(rect.height());
        let half_diagonal = 0.5 * rect.size().length();
        let (main, inner) = match around {
            Some(r) => (r + 8.0 + short * (0.06 * self.bass + 0.03 * self.impulse), r + 8.0),
            None => (self.main_radius_fraction() * short, 0.0),
        };
        let mut waves = Vec::with_capacity(self.rings.len() + 1);
        for ring in &self.rings {
            if let Some((radius, fade)) = self.ring_state(ring, short, inner, half_diagonal) {
                waves.push(Wave {
                    radius,
                    thickness: 14.0 + 14.0 * ring.strength,
                    weight: (0.45 + 0.55 * ring.strength) * fade,
                    mids: ring.mids * fade,
                    treble: ring.treble * fade,
                    spectrum: ring.spectrum.map(|v| v * fade * 0.6),
                });
            }
        }
        // The main wave goes last so it is drawn on top.
        waves.push(Wave {
            radius: main,
            thickness: 18.0,
            weight: (0.30 + 0.70 * self.level).clamp(0.0, 1.0) * (self.level / (IDLE_LEVEL * 4.0)).min(1.0),
            mids: self.mids,
            treble: self.treble,
            spectrum: soften(&self.spectrum),
        });
        waves
    }

    /// Draws the wave behind everything else in `rect`, centred in it unless
    /// `anchor` gives a circle (centre and radius) to wrap.
    pub fn paint(&self, painter: &Painter, rect: Rect, style: Style, anchor: Option<(Pos2, f32)>) {
        // The compact spectrum keeps its baseline when the music stops.
        if !self.animating() && style.look != Look::Spectrum {
            return;
        }
        let painter = painter.with_clip_rect(rect);
        let palette = Palette {
            low: style.shade(style.low).map(f32::from),
            high: style.shade(style.high).map(f32::from),
            gain: 0.35 + 1.1 * style.strength.clamp(0.0, 1.0),
        };
        let center = anchor.map_or(rect.center(), |a| a.0);
        let waves = self.waves(rect, anchor.map(|a| a.1));
        let short = rect.width().min(rect.height());
        match style.look {
            Look::Glow => self.paint_glow(&painter, center, short, &palette, trim(&waves, style.quality), detail(style.quality)),
            Look::Lines => self.paint_lines(&painter, center, short, &palette, trim(&waves, style.quality), detail(style.quality)),
            Look::Ascii if style.ascii.columns => self.paint_ascii_columns(&painter, rect, &palette, style.ascii),
            Look::Ascii => self.paint_ascii(&painter, rect, center, &palette, trim(&waves, style.quality), style.ascii),
            Look::Circle => self.paint_circle(&painter, center, short, anchor.map(|a| a.1), &palette),
            Look::Spectrum => self.paint_spectrum(&painter, rect, &palette),
            Look::Ambient => self.paint_ambient(&painter, center, short, anchor.map(|a| a.1), &palette, detail(style.quality)),
        }
    }

    /// Unit direction and edge radius at `count` points around a wave.
    fn outline(&self, w: &Wave, count: usize, short: f32) -> Vec<(f32, Vec2, f32)> {
        (0..count)
            .map(|i| {
                let theta = i as f32 / count as f32 * TAU;
                (theta, Vec2::new(theta.cos(), theta.sin()), edge(w, theta, self.phase, short))
            })
            .collect()
    }

    fn line(painter: &Painter, center: Pos2, outline: &[(f32, Vec2, f32)], shift: f32, width: f32, palette: &Palette, alpha: f32) {
        let points: Vec<Pos2> = outline.iter().map(|(_, dir, r)| center + *dir * (r + shift).max(0.0)).collect();
        let palette = *palette;
        // Colour each point by its height, so the line fades from one colour to the other.
        let stroke = PathStroke::new_uv(width, move |_, pos| {
            let d = pos - center;
            palette.at(height_of(d.y.atan2(d.x)), alpha)
        });
        painter.add(Shape::closed_line(points, stroke));
    }

    /// A ring of soft colour. `stops` are (distance from the edge, opacity),
    /// from the inside out.
    fn band(painter: &Painter, center: Pos2, outline: &[(f32, Vec2, f32)], stops: &[(f32, f32)], palette: &Palette) {
        let n = outline.len() as u32;
        let k = stops.len() as u32;
        let mut mesh = Mesh::default();
        for (theta, dir, r) in outline {
            let height = height_of(*theta);
            for (offset, alpha) in stops {
                mesh.colored_vertex(center + *dir * (r + offset).max(0.0), palette.at(height, *alpha));
            }
        }
        for i in 0..n {
            let j = (i + 1) % n;
            for s in 0..k - 1 {
                let (a, b) = (i * k + s, j * k + s);
                mesh.add_triangle(a, b, a + 1);
                mesh.add_triangle(b, b + 1, a + 1);
            }
        }
        painter.add(Shape::mesh(mesh));
    }

    fn paint_glow(&self, painter: &Painter, center: Pos2, short: f32, palette: &Palette, waves: &[Wave], detail: usize) {
        let Some((main, rings)) = waves.split_last() else { return };
        for w in rings.iter().filter(|w| w.weight >= 0.01) {
            let a = w.weight;
            let outline = self.outline(w, 96 / detail, short);
            let deep = w.thickness * 1.8;
            Self::band(painter, center, &outline, &[(-deep, 0.0), (-6.0, 24.0 * a), (0.0, 56.0 * a), (6.0, 0.0)], palette);
            // A bright crest with a fainter one trailing, like water.
            Self::line(painter, center, &outline, 0.0, 1.3, palette, 115.0 * a);
            if detail == 1 {
                Self::line(painter, center, &outline, -w.thickness * 0.9, 1.0, palette, 36.0 * a);
            }
        }
        if main.weight < 0.01 {
            return;
        }
        let a = main.weight;
        let outline = self.outline(main, 160 / detail, short);
        let halo = main.thickness * 2.2 + 14.0 * self.impulse;
        Self::band(
            painter,
            center,
            &outline,
            &[(-main.radius * 0.55, 0.0), (-16.0, 34.0 * a), (0.0, 105.0 * a), (12.0, 40.0 * a), (halo, 0.0)],
            palette,
        );
        Self::line(painter, center, &outline, 0.0, 2.2, palette, 225.0 * a);
        Self::line(painter, center, &outline, -10.0, 1.0, palette, 70.0 * a);
    }

    fn paint_lines(&self, painter: &Painter, center: Pos2, short: f32, palette: &Palette, waves: &[Wave], detail: usize) {
        let last = waves.len().saturating_sub(1);
        for (n, w) in waves.iter().enumerate() {
            if w.weight < 0.01 {
                continue;
            }
            // The main wave (always last) gets more points and a soft glow;
            // the fading rings stay simple, which keeps drawing cheap.
            let main = n == last;
            let outline = self.outline(w, if main { 160 } else { 90 } / detail, short);
            if main {
                Self::line(painter, center, &outline, 0.0, 8.0, palette, 40.0 * w.weight);
            }
            Self::line(painter, center, &outline, 0.0, if main { 1.8 } else { 1.3 }, palette, 180.0 * w.weight);
        }
    }

    fn paint_ascii(&self, painter: &Painter, rect: Rect, center: Pos2, palette: &Palette, waves: &[Wave], ascii: Ascii) {
        let short = rect.width().min(rect.height());
        let glyphs = Glyphs::new(painter, ascii);
        let cell = ascii.cell();
        let cols = (rect.width() / cell.x) as usize;
        let rows = (rect.height() / cell.y) as usize;
        // Centre the grid so the margins match on both sides.
        let origin = rect.min + 0.5 * (rect.size() - Vec2::new(cols as f32 * cell.x, rows as f32 * cell.y));
        let reaches: Vec<f32> = waves.iter().map(|w| w.thickness + w.reach(short)).collect();
        for row in 0..rows {
            for col in 0..cols {
                let pos = origin + Vec2::new((col as f32 + 0.5) * cell.x, (row as f32 + 0.5) * cell.y);
                let d = pos - center;
                let dist = d.length();
                let mut best = 0.0_f32;
                let mut theta = None;
                for (w, reach) in waves.iter().zip(&reaches) {
                    // Skip cells that can't be near this wave without the costly angle maths.
                    if (dist - w.radius).abs() > *reach {
                        continue;
                    }
                    let theta = *theta.get_or_insert_with(|| d.y.atan2(d.x).rem_euclid(TAU));
                    let off = (dist - edge(w, theta, self.phase, short)).abs() / w.thickness;
                    if off < 1.0 {
                        best = best.max((1.0_f32 - off).powf(1.4) * w.weight);
                    }
                }
                glyphs.put(painter, pos, best, palette, height_of(theta.unwrap_or(0.0)));
            }
        }
    }

    /// ASCII as a spectrum: a column of characters per slice of pitch, low on
    /// the left, rising from the bottom.
    fn paint_ascii_columns(&self, painter: &Painter, rect: Rect, palette: &Palette, ascii: Ascii) {
        let glyphs = Glyphs::new(painter, ascii);
        let cell = ascii.cell();
        let cols = (rect.width() / cell.x) as usize;
        let rows = (rect.height() * 0.45 / cell.y) as usize;
        let spectrum = soften(&self.spectrum);
        let left = rect.left() + 0.5 * (rect.width() - cols as f32 * cell.x);
        for col in 0..cols {
            let across = (col as f32 + 0.5) / cols.max(1) as f32;
            let filled = sample(&spectrum, across) * rows as f32;
            for row in 0..(filled.ceil() as usize).min(rows) {
                // Brightest at the foot of each column.
                let strength = 1.0 - 0.75 * row as f32 / rows.max(1) as f32;
                let pos = Pos2::new(left + (col as f32 + 0.5) * cell.x, rect.bottom() - (row as f32 + 0.5) * cell.y);
                glyphs.put(painter, pos, strength, palette, across);
            }
        }
    }

    /// Bars standing out from a circle, low notes at the bottom.
    fn paint_circle(&self, painter: &Painter, center: Pos2, short: f32, around: Option<f32>, palette: &Palette) {
        const BARS: usize = 72;
        let base = match around {
            Some(r) => r + 10.0,
            None => (0.16 + 0.04 * self.bass + 0.02 * self.impulse) * short,
        };
        let longest = if around.is_some() { 0.10 * short } else { 0.17 * short };
        let width = (TAU * base / BARS as f32 * 0.55).clamp(1.5, 7.0);
        let spectrum = soften(&self.spectrum);
        let fade = (self.level / (IDLE_LEVEL * 4.0)).min(1.0);
        for i in 0..BARS {
            let theta = (i as f32 + 0.5) / BARS as f32 * TAU;
            let dir = Vec2::new(theta.cos(), theta.sin());
            let height = height_of(theta);
            let length = 2.0 + longest * sample(&spectrum, height);
            painter.line_segment(
                [center + dir * base, center + dir * (base + length)],
                (width, palette.at(height, 190.0 * fade)),
            );
        }
    }

    /// A small row of bars, low notes on the left, standing on a faint line.
    fn paint_spectrum(&self, painter: &Painter, rect: Rect, palette: &Palette) {
        let width = rect.width().min(420.0);
        let area = Rect::from_center_size(rect.center(), Vec2::new(width, (rect.height() - 8.0).max(8.0)));
        let step = width / SPECTRUM as f32;
        let spectrum = soften(&self.spectrum);
        for (i, energy) in spectrum.iter().enumerate() {
            let across = i as f32 / (SPECTRUM - 1) as f32;
            let x = area.left() + i as f32 * step;
            let h = 2.0 + (area.height() - 2.0) * energy;
            let bar = Rect::from_min_max(Pos2::new(x + step * 0.18, area.bottom() - h), Pos2::new(x + step * 0.82, area.bottom()));
            painter.rect_filled(bar, 2.0, palette.at(across, 200.0));
        }
    }

    /// Large pools of colour drifting behind two soft, flowing rings. It swells
    /// with the music but has no beats and no sharp edges.
    fn paint_ambient(&self, painter: &Painter, center: Pos2, short: f32, around: Option<f32>, palette: &Palette, detail: usize) {
        let calm = self.calm.clamp(0.0, 1.0);
        let fade = (calm / (IDLE_LEVEL * 8.0)).min(1.0);
        let turn = self.time * 0.16;

        let points = (48 / detail) as u32;
        for (n, height) in [0.0_f32, 1.0, 0.5].into_iter().enumerate() {
            let angle = turn + n as f32 * TAU / 3.0;
            let middle = center + Vec2::new(angle.cos(), angle.sin()) * (0.18 * short);
            let radius = short * (0.34 + 0.14 * calm + 0.03 * (turn * 2.0 + n as f32).sin());
            let mut mesh = Mesh::default();
            mesh.colored_vertex(middle, palette.at(height, 80.0 * fade));
            // A ring halfway out keeps the colour full before it fades away.
            for (reach, alpha) in [(0.55, 42.0), (1.0, 0.0)] {
                for i in 0..points {
                    let t = i as f32 / points as f32 * TAU;
                    mesh.colored_vertex(middle + Vec2::new(t.cos(), t.sin()) * (radius * reach), palette.at(height, alpha * fade));
                }
            }
            for i in 0..points {
                let j = (i + 1) % points;
                let (a, b, c, d) = (1 + i, 1 + j, 1 + points + i, 1 + points + j);
                mesh.add_triangle(0, a, b);
                mesh.add_triangle(a, c, b);
                mesh.add_triangle(b, c, d);
            }
            painter.add(Shape::mesh(mesh));
        }

        let inner = around.map_or(0.22 * short, |r| r + 0.06 * short);
        let slow = soften(&soften(&self.drift));
        let count = 120 / detail;
        for ring in 0..2 {
            let side = if ring == 0 { 1.0 } else { -1.0 };
            let base = inner + short * (0.085 * ring as f32 + 0.05 * calm);
            let outline: Vec<(f32, Vec2, f32)> = (0..count)
                .map(|i| {
                    let theta = i as f32 / count as f32 * TAU;
                    let waves = 0.018 * (3.0 * theta + side * turn * 2.5).sin()
                        + 0.011 * (5.0 * theta - side * turn * 1.7).sin();
                    let radius = base + short * (waves + 0.055 * sample(&slow, height_of(theta)));
                    (theta, Vec2::new(theta.cos(), theta.sin()), radius)
                })
                .collect();
            let strength = fade * (0.55 + 0.45 * calm) * if ring == 0 { 1.0 } else { 0.65 };
            let width = 0.05 * short;
            Self::band(
                painter,
                center,
                &outline,
                &[(-width, 0.0), (0.0, 90.0 * strength), (width, 0.0)],
                palette,
            );
            Self::line(painter, center, &outline, 0.0, 1.6, palette, 120.0 * strength);
        }
    }
}

/// How many times fewer points to use along an outline.
fn detail(quality: Quality) -> usize {
    if quality == Quality::Saver { 2 } else { 1 }
}

/// In saver mode only the newest rings are drawn, with the main wave.
fn trim(waves: &[Wave], quality: Quality) -> &[Wave] {
    let keep = if quality == Quality::Saver { 4 } else { waves.len() };
    &waves[waves.len().saturating_sub(keep)..]
}

/// The value of the spectrum at `at`, from 0 (lowest) to 1 (highest).
fn sample(spectrum: &[f32; SPECTRUM], at: f32) -> f32 {
    let x = at.clamp(0.0, 1.0) * (SPECTRUM - 1) as f32;
    let i = (x as usize).min(SPECTRUM - 2);
    spectrum[i] + (spectrum[i + 1] - spectrum[i]) * (x - i as f32)
}

/// The characters of one set, laid out once per frame and then reused for
/// every cell.
struct Glyphs(Vec<std::sync::Arc<egui::Galley>>);

impl Glyphs {
    fn new(painter: &Painter, ascii: Ascii) -> Self {
        let font = FontId::monospace(ascii.size as f32);
        Glyphs(
            ascii
                .set
                .glyphs()
                .iter()
                .map(|g| painter.layout_no_wrap(g.to_string(), font.clone(), Color32::PLACEHOLDER))
                .collect(),
        )
    }

    /// Draws the character for `strength` (0 to 1) centred on `pos`.
    fn put(&self, painter: &Painter, pos: Pos2, strength: f32, palette: &Palette, height: f32) {
        let step = (strength * self.0.len() as f32).ceil() as usize;
        if step == 0 {
            return;
        }
        let i = step.min(self.0.len()) - 1;
        let color = palette.at(height, ALPHA[i.min(ALPHA.len() - 1)] as f32);
        let galley = self.0[i].clone();
        painter.galley(pos - 0.5 * galley.size(), galley, color);
    }
}

/// The two colours of the chosen pair and how bold to draw them.
#[derive(Clone, Copy)]
struct Palette {
    low: [f32; 3],
    high: [f32; 3],
    gain: f32,
}

impl Palette {
    /// The colour at `height` (0 bottom, 1 top) with opacity `alpha` (0 to 255).
    fn at(&self, height: f32, alpha: f32) -> Color32 {
        let mix = |i: usize| (self.low[i] + (self.high[i] - self.low[i]) * height) as u8;
        Color32::from_rgba_unmultiplied(mix(0), mix(1), mix(2), (alpha * self.gain).clamp(0.0, 255.0) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::AsciiSet;

    fn loud(bass: f32) -> Features {
        Features { bass, mids: 0.5, treble: 0.3, level: 0.8, spectrum: [bass; SPECTRUM] }
    }

    /// Runs the animation for `secs` at `fps` with constant input.
    fn run(v: &mut Visualizer, secs: f32, fps: f32, f: Features) {
        for _ in 0..(secs * fps) as usize {
            v.update(1.0 / fps, f, None);
        }
    }

    #[test]
    fn off_means_no_listener_and_no_animation() {
        let ctx = egui::Context::default();
        let mut v = Visualizer::default();
        v.sync(false, &Source::default(), Look::Glow, Quality::Smooth, &ctx);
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
    fn hidden_means_no_redraws() {
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.8), Some(1.0));
        assert!(v.next_wake().is_some());
        v.set_hidden(true);
        assert!(v.next_wake().is_none() && !v.animating() && v.rings.is_empty());
    }

    #[test]
    fn saver_mode_draws_less_often() {
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.8), Some(1.0));
        let smooth = v.next_wake().unwrap();
        v.quality = Quality::Saver;
        assert!(v.next_wake().unwrap() >= smooth * 4);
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
                let (radius, fade) = v.ring_state(ring, short, 0.0, half_diag).unwrap();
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
            let spectrum = std::array::from_fn(|k| f(8 + k as u32));
            let w = Wave { radius: 50.0 + f(7) * 300.0, thickness: 20.0, weight: 1.0, mids, treble, spectrum };
            let e = edge(&w, theta, phase, 600.0);
            assert!(e.is_finite());
            assert!((e - w.radius).abs() <= w.reach(600.0) + 1e-3);
        }
    }

    #[test]
    fn low_notes_are_at_the_bottom_and_both_sides_match() {
        // Screen coordinates: a quarter turn points down.
        assert!(height_of(PI / 2.0) < 0.01);
        assert!(height_of(PI * 1.5) > 0.99);
        assert!((height_of(0.0) - height_of(PI)).abs() < 1e-5);
    }

    #[test]
    fn wrapping_a_ring_keeps_every_wave_outside_it() {
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.8), Some(1.0));
        run(&mut v, 0.3, 60.0, loud(0.8));
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        assert!(v.waves(rect, Some(115.0)).iter().all(|w| w.radius >= 115.0));
    }

    #[test]
    fn no_ticked_apps_means_no_listener() {
        let ctx = egui::Context::default();
        let mut v = Visualizer::default();
        v.sync(true, &Source::Apps(Vec::new()), Look::Glow, Quality::Smooth, &ctx);
        assert_eq!(v.status(), Status::NoApps);
        assert!(!v.animating());
    }

    #[test]
    fn bad_input_cannot_break_the_animation() {
        let mut v = Visualizer::default();
        let nasty = Features { bass: 5.0, mids: -3.0, treble: 1e9, level: 2.0, spectrum: [9.0; SPECTRUM] };
        for _ in 0..100 {
            v.update(1000.0, nasty, Some(50.0));
        }
        for x in [v.bass, v.mids, v.treble, v.level, v.impulse, v.time] {
            assert!(x.is_finite());
        }
        assert!(v.bass <= 1.0 && v.mids >= 0.0 && v.level <= 1.0);
    }

    #[test]
    fn every_look_draws_without_panicking() {
        let ctx = egui::Context::default();
        let mut v = Visualizer::default();
        v.update(0.016, loud(0.8), Some(1.0));
        run(&mut v, 0.3, 60.0, loud(0.8));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
            for look in Look::ALL {
                for set in AsciiSet::ALL {
                    for columns in [false, true] {
                        let ascii = Ascii { set, size: 14, columns };
                        let quality = if columns { Quality::Saver } else { Quality::Smooth };
                        let style = Style { look, dark: look != Look::Lines, strength: 1.0, ascii, quality, ..Style::default() };
                        v.paint(ui.painter(), rect, style, None);
                        v.paint(ui.painter(), rect, style, Some((rect.center(), 100.0)));
                    }
                }
            }
        });
        output.textures_delta.clear();
    }
}
