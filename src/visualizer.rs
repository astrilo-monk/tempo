//! The "sound ripple" background: every beat drops a ring of ASCII characters
//! in the middle of the window that spreads outwards and fades, like a drop in
//! water.
//!
//! Memory use is a handful of small structs: at most `MAX_RINGS` rings, and the
//! picture is drawn straight to the screen each frame, never stored. When it is
//! switched off the listener is dropped, so it costs nothing.

use crate::audio::Capture;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Rect, Vec2};
use std::time::{Duration, Instant};

/// Four neon colours that look nothing like the app's normal blue/green/red.
pub const COLORS: [(&str, [u8; 3]); 4] = [
    ("Plasma", [255, 46, 196]),
    ("Acid", [198, 255, 0]),
    ("Glacier", [0, 255, 200]),
    ("Ultraviolet", [168, 85, 255]),
];

const MAX_RINGS: usize = 8;
/// How long a ring lives, in seconds.
const LIFE: f32 = 2.8;
const CELL: Vec2 = Vec2::new(11.0, 19.0);
const GLYPHS: [&str; 6] = [".", ":", "+", "o", "O", "@"];
/// Opacity of each brightness step. Kept low so text on top stays readable.
const ALPHA: [u8; 6] = [24, 45, 70, 95, 115, 135];

struct Ring {
    born: Instant,
    strength: f32,
    /// Treble at the moment of the beat; makes the ring edge shimmer.
    shimmer: f32,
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
    rings: Vec<Ring>,
}

impl Visualizer {
    /// Starts or stops listening to match the setting.
    pub fn sync(&mut self, wanted: bool, ctx: &egui::Context) {
        if !wanted {
            if self.capture.is_some() || self.error.is_some() || !self.rings.is_empty() {
                self.capture = None;
                self.error = None;
                self.rings.clear();
                self.seen_beats = 0;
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

    /// Turns new beats into rings and removes finished ones.
    pub fn tick(&mut self) {
        if let Some(c) = &self.capture {
            let seq = c.shared.beat_seq();
            if seq != self.seen_beats {
                self.seen_beats = seq;
                if self.rings.len() >= MAX_RINGS {
                    self.rings.remove(0);
                }
                self.rings.push(Ring {
                    born: Instant::now(),
                    strength: c.shared.beat_strength(),
                    shimmer: c.shared.high(),
                });
            }
        }
        self.rings.retain(|r| r.born.elapsed().as_secs_f32() < LIFE);
    }

    /// True while rings are moving, so the window keeps redrawing.
    pub fn animating(&self) -> bool {
        !self.rings.is_empty()
    }

    pub fn next_wake(&self) -> Option<Duration> {
        self.animating().then(|| Duration::from_millis(40))
    }

    pub fn status(&self) -> Status {
        if let Some(e) = &self.error {
            return Status::Unavailable(e.clone());
        }
        match &self.capture {
            None => Status::Off,
            Some(c) if c.shared.level() > 0.05 => Status::Hearing,
            Some(_) => Status::Quiet,
        }
    }

    /// Draws the rings behind everything else in `rect`.
    pub fn paint(&self, painter: &Painter, rect: Rect, color: usize, dark: bool) {
        if self.rings.is_empty() {
            return;
        }
        let painter = painter.with_clip_rect(rect);
        let [mut r, mut g, mut b] = COLORS[color.min(COLORS.len() - 1)].1;
        if !dark {
            // Neon on white needs to be darker to show up.
            (r, g, b) = ((r as f32 * 0.7) as u8, (g as f32 * 0.7) as u8, (b as f32 * 0.7) as u8);
        }
        let font = FontId::monospace(14.0);
        let center = rect.center();
        let max_radius = 0.5 * rect.size().length();

        struct Live {
            radius: f32,
            thickness: f32,
            fade: f32,
            wobble: f32,
            phase: f32,
            weight: f32,
        }
        let live: Vec<Live> = self
            .rings
            .iter()
            .map(|ring| {
                let age = ring.born.elapsed().as_secs_f32();
                let u = (age / LIFE).clamp(0.0, 1.0);
                Live {
                    radius: max_radius * (0.6 * u + 0.4 * (1.0 - (1.0 - u) * (1.0 - u))),
                    thickness: 20.0 + 16.0 * ring.strength,
                    fade: (1.0 - u).powf(1.3),
                    wobble: 7.0 * ring.shimmer * ring.strength,
                    phase: age * 4.0,
                    weight: 0.55 + 0.45 * ring.strength,
                }
            })
            .collect();

        let cols = (rect.width() / CELL.x) as usize;
        let rows = (rect.height() / CELL.y) as usize;
        for row in 0..rows {
            for col in 0..cols {
                let pos = rect.min + Vec2::new((col as f32 + 0.5) * CELL.x, (row as f32 + 0.5) * CELL.y);
                let d = pos - center;
                let dist = d.length();
                let mut best = 0.0_f32;
                for l in &live {
                    if (dist - l.radius).abs() > l.thickness + l.wobble {
                        continue;
                    }
                    let edge = if l.wobble > 0.0 {
                        l.radius + l.wobble * (d.y.atan2(d.x) * 7.0 + l.phase).sin()
                    } else {
                        l.radius
                    };
                    let off = (dist - edge).abs() / l.thickness;
                    if off < 1.0 {
                        best = best.max((1.0_f32 - off).powf(1.4) * l.fade * l.weight);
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
    fn off_means_no_listener_and_no_rings() {
        let ctx = egui::Context::default();
        let mut v = Visualizer::default();
        v.sync(false, &ctx);
        assert_eq!(v.status(), Status::Off);
        assert!(!v.animating());
        assert!(v.next_wake().is_none());
    }
}
