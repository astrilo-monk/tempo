//! A one-line picture of whatever is running, shared by the tray, the mini
//! timer and the notifications so they all describe the same thing.

use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pomodoro,
    Timer,
    Stopwatch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Glance {
    pub tool: Tool,
    /// "Focus", "Short break", "Long break", "Timer" or "Stopwatch".
    pub what: String,
    /// The task or session label; empty when there isn't one.
    pub label: String,
    /// Remaining time (or elapsed, for the stopwatch), already formatted.
    pub time: String,
    pub running: bool,
    /// Progress through the current phase, 0 to 1. Zero for the stopwatch.
    pub frac: f32,
    pub color: Color32,
}

impl Glance {
    /// "24:31 · Focus - Compiler Design (paused)". Kept short enough for the
    /// tray tooltip, which Windows cuts off at 127 characters.
    pub fn summary(&self) -> String {
        let mut s = format!("{} · {}", self.time, self.what);
        if !self.label.trim().is_empty() {
            s.push_str(" - ");
            s.push_str(self.label.trim());
        }
        if !self.running {
            s.push_str(" (paused)");
        }
        clip(&s, 120)
    }
}

/// Cuts text to `max` characters, adding an ellipsis when it had to.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(label: &str, running: bool) -> Glance {
        Glance {
            tool: Tool::Pomodoro,
            what: "Focus".into(),
            label: label.into(),
            time: "24:31".into(),
            running,
            frac: 0.1,
            color: Color32::WHITE,
        }
    }

    #[test]
    fn summary_reads_naturally() {
        assert_eq!(g("Compiler Design", true).summary(), "24:31 · Focus - Compiler Design");
        assert_eq!(g("", false).summary(), "24:31 · Focus (paused)");
    }

    #[test]
    fn long_labels_are_clipped() {
        let long = "x".repeat(300);
        assert!(g(&long, true).summary().chars().count() <= 120);
        assert!(g(&long, true).summary().ends_with('…'));
    }
}
