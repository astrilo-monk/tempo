//! Picking a session back up after Tempo closed, crashed, or the computer
//! slept or restarted.
//!
//! While a session is open a small snapshot of it is kept in the database,
//! refreshed every few seconds. Only time seen passing while Tempo was running
//! is ever counted: time away is shown to you but never added, and nothing
//! restarts until you choose.

use crate::util::fmt_total;
use std::time::Duration;

/// How often a running session is saved. A crash loses at most this much.
pub const HEARTBEAT: Duration = Duration::from_secs(15);

/// A running timer is looked at every second, so a silence this long means the
/// computer was asleep (or its clock was moved forward).
const SLEEP_GAP: Duration = Duration::from_secs(120);

/// An open session as it was last saved.
#[derive(Clone, PartialEq, Debug)]
pub struct Snapshot {
    /// `focus`, `short` or `long`.
    pub phase: String,
    pub label: String,
    pub started_unix: i64,
    pub total_secs: i64,
    /// Time actually counted, pauses left out.
    pub elapsed_secs: i64,
    pub running: bool,
    /// Wall clock time of this save.
    pub seen_unix: i64,
    pub cycle: u32,
    /// Name, encoded steps and position of the routine, if one was running.
    pub routine: String,
    pub steps: String,
    pub at: usize,
}

impl Snapshot {
    /// True for a routine step that was waiting for you to press Start.
    pub fn unstarted(&self) -> bool {
        !self.running && self.elapsed_secs == 0
    }

    /// True if `other` differs in more than the passing of time.
    pub fn changed_from(&self, other: &Snapshot) -> bool {
        Snapshot { elapsed_secs: 0, seen_unix: 0, ..self.clone() }
            != Snapshot { elapsed_secs: 0, seen_unix: 0, ..other.clone() }
    }
}

/// Whether the time since the last look means the computer stopped. The two
/// clocks are both checked because some systems pause one during sleep.
pub fn slept(steady_gap: Duration, wall_gap: Duration) -> bool {
    steady_gap.max(wall_gap) > SLEEP_GAP
}

/// How long ago the session was last saved, in words. A clock that has gone
/// backwards makes that unknowable.
pub fn away_text(now_unix: i64, seen_unix: i64) -> String {
    let away = now_unix - seen_unix;
    if away < 0 {
        "Your clock has moved back since then, so how long you were away is unknown.".into()
    } else if away < 60 {
        "That was less than a minute ago.".into()
    } else {
        format!("That was {} ago.", fmt_total(away - away % 60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_delays_are_not_sleep() {
        let s = Duration::from_secs;
        assert!(!slept(s(1), s(1)));
        assert!(!slept(s(90), s(90)));
        assert!(slept(s(1), s(3600)));
        assert!(slept(s(3600), s(0)));
    }

    #[test]
    fn a_clock_moved_back_is_admitted() {
        assert!(away_text(100, 500).contains("unknown"));
        assert_eq!(away_text(7300, 100), "That was 2h 00m ago.");
        assert!(away_text(130, 100).contains("less than a minute"));
    }
}
