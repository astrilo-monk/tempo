//! Update checks. Tempo never updates itself and never needs the network. A
//! check only asks GitHub which release is newest and tells you; downloading
//! and installing is your choice. Automatic checks are off until you tick the
//! box in Settings, and happen at most once a week.

use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "astrilo-monk/tempo";
/// Days between automatic checks.
const EVERY_DAYS: i64 = 7;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing checked yet this session.
    Idle,
    Checking,
    UpToDate,
    /// A newer version exists.
    Available { version: String, url: String },
    Failed(String),
}

pub struct Updater {
    pub state: State,
    rx: Option<Receiver<Result<String, String>>>,
    /// Set once a newer version has been announced, so it is only said once.
    pub announced: bool,
    /// The automatic check has been considered for this session.
    pub auto_done: bool,
}

impl Updater {
    pub fn new() -> Self {
        Self { state: State::Idle, rx: None, announced: false, auto_done: false }
    }

    pub fn checking(&self) -> bool {
        self.rx.is_some()
    }

    /// Starts a check on its own thread. Does nothing if one is running.
    pub fn check(&mut self, ctx: &egui::Context) {
        if self.rx.is_some() {
            return;
        }
        self.state = State::Checking;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_latest_tag());
            ctx.request_repaint();
        });
    }

    /// Picks up a finished check. Returns true when the state changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("The check was interrupted.".to_string()),
        };
        self.rx = None;
        self.state = match result {
            Ok(tag) if is_newer(&tag, VERSION) => State::Available {
                url: release_url(&tag),
                version: tag.trim_start_matches('v').to_string(),
            },
            Ok(_) => State::UpToDate,
            Err(e) => State::Failed(e),
        };
        true
    }
}

/// Whether an automatic check is due: enabled, and not done in the last week.
pub fn auto_due(enabled: bool, last_day: i64, today: i64) -> bool {
    enabled && (last_day == 0 || today - last_day >= EVERY_DAYS || today < last_day)
}

pub fn release_url(tag: &str) -> String {
    format!("https://github.com/{REPO}/releases/tag/{tag}")
}

pub fn releases_page() -> String {
    format!("https://github.com/{REPO}/releases")
}

/// "v1.2.3", "1.2.3" or "1.2.3-beta" as numbers. Anything else is None.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let core = text.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Pulls `tag_name` out of GitHub's "latest release" JSON. It comes before the
/// long release text, so the first match is the real one.
pub fn tag_from_json(json: &str) -> Option<String> {
    let rest = &json[json.find("\"tag_name\"")? + "\"tag_name\"".len()..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let tag = &rest[..rest.find('"')?];
    (!tag.is_empty() && tag.len() < 40 && !tag.contains('\\')).then(|| tag.to_string())
}

/// Asks GitHub for the newest release. Uses the `curl` that ships with
/// Windows 10 and later and with most Linux systems, so Tempo needs no
/// networking code of its own.
fn fetch_latest_tag() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    #[cfg(windows)]
    let program = "curl.exe";
    #[cfg(not(windows))]
    let program = "curl";
    let mut cmd = std::process::Command::new(program);
    cmd.args(["--silent", "--show-error", "--location", "--max-time", "12", "--fail"])
        .args(["--header", &format!("User-Agent: Tempo/{VERSION}")])
        .args(["--header", "Accept: application/vnd.github+json"])
        .arg(&url)
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let out = cmd.output().map_err(|_| "Couldn't run curl, so the check can't be made.".to_string())?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        let why = why.trim();
        return Err(if why.contains("404") {
            "No release has been published yet.".to_string()
        } else if why.is_empty() {
            "Couldn't reach GitHub. Are you online?".to_string()
        } else {
            format!("Couldn't reach GitHub. ({})", crate::glance::clip(why, 80))
        });
    }
    let body = String::from_utf8_lossy(&out.stdout);
    tag_from_json(&body).ok_or_else(|| "GitHub's answer wasn't in the expected form.".to_string())
}

/// Opens a web page in the default browser.
pub fn open_in_browser(url: &str) {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    #[cfg(target_os = "macos")]
    let program = "open";
    let _ = std::process::Command::new(program).arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("2.0.1-beta.1"), Some((2, 0, 1)));
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("v0.3.0", "0.2.0"));
        assert!(is_newer("v0.10.0", "0.9.9"), "numbers, not text");
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.0", "0.2.0"), "never offers a downgrade");
        assert!(!is_newer("nonsense", "0.2.0"));
    }

    #[test]
    fn finds_the_tag_in_github_json() {
        let json = r#"{"url":"x","html_url":"y","id":1,"tag_name":"v0.3.0","name":"v0.3.0","body":"mentions \"tag_name\": \"v9.9.9\" in the notes"}"#;
        assert_eq!(tag_from_json(json).as_deref(), Some("v0.3.0"));
        assert_eq!(tag_from_json(r#"{ "tag_name" : "v1.0.0" }"#).as_deref(), Some("v1.0.0"));
        assert_eq!(tag_from_json(r#"{"message":"Not Found"}"#), None);
        assert_eq!(tag_from_json(r#"{"tag_name":""}"#), None);
    }

    #[test]
    fn automatic_checks_are_weekly_and_opt_in() {
        assert!(!auto_due(false, 0, 100_000), "off by default");
        assert!(auto_due(true, 0, 100_000), "first time");
        assert!(!auto_due(true, 99_995, 100_000), "checked 5 days ago");
        assert!(auto_due(true, 99_993, 100_000), "7 days ago");
        assert!(auto_due(true, 100_050, 100_000), "clock went backwards");
    }

    #[test]
    fn release_links_point_at_the_repo() {
        assert_eq!(release_url("v0.3.0"), "https://github.com/astrilo-monk/tempo/releases/tag/v0.3.0");
    }
}
