use std::time::Duration;

/// 1h 05m style, for totals.
pub fn fmt_total(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{secs}s")
    }
}

/// MM:SS or H:MM:SS for countdowns (rounds up so 0:00 only shows at the end).
pub fn fmt_countdown(d: Duration) -> String {
    let mut secs = d.as_secs();
    if d.subsec_nanos() > 0 {
        secs += 1;
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// MM:SS.cc or H:MM:SS.cc for the stopwatch.
pub fn fmt_stopwatch(d: Duration) -> String {
    let cs = d.subsec_millis() / 10;
    let secs = d.as_secs();
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{cs:02}")
    } else {
        format!("{m:02}:{s:02}.{cs:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_rounds_up() {
        assert_eq!(fmt_countdown(Duration::from_millis(1)), "00:01");
        assert_eq!(fmt_countdown(Duration::from_secs(0)), "00:00");
        assert_eq!(fmt_countdown(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn stopwatch_format() {
        assert_eq!(fmt_stopwatch(Duration::from_millis(12480)), "00:12.48");
    }

    #[test]
    fn totals() {
        assert_eq!(fmt_total(30), "30s");
        assert_eq!(fmt_total(1500), "25m");
        assert_eq!(fmt_total(6600), "1h 50m");
    }
}
