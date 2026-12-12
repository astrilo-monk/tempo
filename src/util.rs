use std::time::Duration;

/// How long until a countdown's display next changes (it rounds up to whole
/// seconds), plus a few milliseconds of margin. Lets the app sleep in between.
pub fn until_next_second(remaining: Duration) -> Duration {
    let sub = remaining.subsec_nanos();
    let wait = if sub == 0 { Duration::from_secs(1) } else { Duration::from_nanos(sub as u64) };
    wait + Duration::from_millis(8)
}

/// 48 KB / 1.2 MB style, for file sizes.
pub fn fmt_bytes(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1} MB", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{} KB", (n as f64 / 1e3).round() as u64)
    } else {
        format!("{n} B")
    }
}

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
    fn wakes_when_the_display_changes() {
        let w = until_next_second(Duration::from_millis(24_300));
        assert!(w >= Duration::from_millis(300) && w < Duration::from_millis(320));
        let w = until_next_second(Duration::from_secs(10));
        assert!(w >= Duration::from_secs(1) && w < Duration::from_millis(1020));
    }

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
    fn bytes() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(48_200), "48 KB");
        assert_eq!(fmt_bytes(1_250_000), "1.2 MB");
    }

    #[test]
    fn totals() {
        assert_eq!(fmt_total(30), "30s");
        assert_eq!(fmt_total(1500), "25m");
        assert_eq!(fmt_total(6600), "1h 50m");
    }
}
