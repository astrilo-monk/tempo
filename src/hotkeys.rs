//! Global keyboard shortcuts: work from any app, even while Tempo is hidden in
//! the tray. The combos are plain text such as "Ctrl+Alt+P" so they can be
//! stored in the settings table and shown to the user as they are.

use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::sync::{Mutex, mpsc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Start, pause or resume whatever is running.
    ToggleRun,
    /// Cancel the running Pomodoro session (saved as cancelled) or reset the
    /// running timer. The stopwatch just pauses and keeps its time.
    StopRun,
    /// Show or hide the main window.
    ToggleWindow,
    /// Show or hide the floating mini timer.
    ToggleMini,
}

impl Action {
    pub const ALL: [Action; 4] =
        [Action::ToggleRun, Action::StopRun, Action::ToggleWindow, Action::ToggleMini];

    pub fn label(self) -> &'static str {
        match self {
            Action::ToggleRun => "Start / pause / resume",
            Action::StopRun => "Cancel the running session",
            Action::ToggleWindow => "Show or hide Tempo",
            Action::ToggleMini => "Show or hide the mini timer",
        }
    }

    pub fn default_combo(self) -> &'static str {
        match self {
            Action::ToggleRun => "Ctrl+Alt+P",
            Action::StopRun => "Ctrl+Alt+R",
            Action::ToggleWindow => "Ctrl+Alt+T",
            Action::ToggleMini => "Ctrl+Alt+M",
        }
    }

    pub fn index(self) -> usize {
        Action::ALL.iter().position(|a| *a == self).unwrap_or(0)
    }
}

/// The default combos, in `Action::ALL` order.
pub fn defaults() -> [String; 4] {
    Action::ALL.map(|a| a.default_combo().to_string())
}

/// A parsed shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// One letter or digit, or F1 to F12, in upper case.
    pub key: String,
}

impl Combo {
    pub fn parse(text: &str) -> Result<Combo, String> {
        let mut c = Combo { ctrl: false, alt: false, shift: false, key: String::new() };
        for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                _ if c.key.is_empty() => c.key = part.to_ascii_uppercase(),
                _ => return Err("Use one key plus modifiers, like Ctrl+Alt+P.".into()),
            }
        }
        if c.key.is_empty() {
            return Err("Add a letter, digit or F-key.".into());
        }
        if code_for(&c.key).is_none() {
            return Err(format!("{} can't be used. Pick a letter, digit or F1 to F12.", c.key));
        }
        c.check()?;
        Ok(c)
    }

    /// Rules that keep a shortcut from clashing with the system or with typing.
    fn check(&self) -> Result<(), String> {
        let mods = [self.ctrl, self.alt, self.shift].iter().filter(|m| **m).count();
        if mods < 2 {
            return Err(
                "Use at least two of Ctrl, Alt and Shift, so it doesn't clash with other apps and typing."
                    .into(),
            );
        }
        if self.alt && self.key == "F4" {
            return Err("Alt+F4 closes windows in Windows.".into());
        }
        if self.ctrl && self.alt && self.key == "F4" {
            return Err("That combination is used by Windows.".into());
        }
        Ok(())
    }

    fn hotkey(&self) -> Option<HotKey> {
        let mut m = Modifiers::empty();
        if self.ctrl {
            m |= Modifiers::CONTROL;
        }
        if self.alt {
            m |= Modifiers::ALT;
        }
        if self.shift {
            m |= Modifiers::SHIFT;
        }
        Some(HotKey::new(Some(m), code_for(&self.key)?))
    }

    /// Builds a combo from a key press, if it is one we allow.
    pub fn from_press(mods: egui::Modifiers, key: egui::Key) -> Option<Combo> {
        let name = key.name().to_ascii_uppercase();
        code_for(&name)?;
        Some(Combo { ctrl: mods.ctrl, alt: mods.alt, shift: mods.shift, key: name })
    }
}

impl std::fmt::Display for Combo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.ctrl {
            write!(f, "Ctrl+")?;
        }
        if self.alt {
            write!(f, "Alt+")?;
        }
        if self.shift {
            write!(f, "Shift+")?;
        }
        write!(f, "{}", self.key)
    }
}

fn code_for(key: &str) -> Option<Code> {
    let mut chars = key.chars();
    let first = chars.next()?;
    let name = if key.len() == 1 && first.is_ascii_uppercase() {
        format!("Key{first}")
    } else if key.len() == 1 && first.is_ascii_digit() {
        format!("Digit{first}")
    } else if first == 'F' && matches!(key[1..].parse::<u32>(), Ok(1..=12)) {
        key.to_string()
    } else {
        return None;
    };
    name.parse::<Code>().ok()
}

/// Checks one combo against the others; returns the message to show, if any.
pub fn problem(combos: &[String; 4], which: usize) -> Option<String> {
    let me = match Combo::parse(&combos[which]) {
        Ok(c) => c,
        Err(e) => return Some(e),
    };
    for (i, other) in combos.iter().enumerate() {
        if i != which && Combo::parse(other).map(|o| o == me).unwrap_or(false) {
            return Some(format!("Already used for \"{}\".", Action::ALL[i].label()));
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Registered and listening.
    Active,
    /// Not registered: shortcuts are off.
    Off,
    /// The system refused it, usually because another app already owns it.
    Failed(String),
}

pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    registered: Vec<HotKey>,
    ids: HashMap<u32, Action>,
    rx: mpsc::Receiver<u32>,
    pub status: [Status; 4],
    /// What was last applied, so settings changes are noticed.
    applied: Option<(bool, [String; 4])>,
    pub unavailable: Option<String>,
}

impl Hotkeys {
    /// Must be created on the thread that runs the window's event loop.
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state() == HotKeyState::Pressed {
                if let Ok(tx) = tx.lock() {
                    let _ = tx.send(e.id());
                }
                // Wake the app even if its window is hidden.
                ctx.request_repaint();
            }
        }));
        let (manager, unavailable) = match GlobalHotKeyManager::new() {
            Ok(m) => (Some(m), None),
            Err(e) => (None, Some(e.to_string())),
        };
        Self {
            manager,
            registered: Vec::new(),
            ids: HashMap::new(),
            rx,
            status: [Status::Off, Status::Off, Status::Off, Status::Off],
            applied: None,
            unavailable,
        }
    }

    /// Registers the shortcuts from the settings if they changed since last time.
    pub fn sync(&mut self, on: bool, combos: &[String; 4]) {
        let wanted = (on, combos.clone());
        if self.applied.as_ref() == Some(&wanted) {
            return;
        }
        self.applied = Some(wanted);
        let Some(manager) = &self.manager else { return };
        for hk in self.registered.drain(..) {
            let _ = manager.unregister(hk);
        }
        self.ids.clear();
        self.status = [Status::Off, Status::Off, Status::Off, Status::Off];
        if !on {
            return;
        }
        for action in Action::ALL {
            let i = action.index();
            let combo = match Combo::parse(&combos[i]) {
                Ok(c) => c,
                Err(e) => {
                    self.status[i] = Status::Failed(e);
                    continue;
                }
            };
            if let Some(msg) = problem(combos, i) {
                self.status[i] = Status::Failed(msg);
                continue;
            }
            let Some(hk) = combo.hotkey() else { continue };
            match manager.register(hk) {
                Ok(()) => {
                    self.ids.insert(hk.id(), action);
                    self.registered.push(hk);
                    self.status[i] = Status::Active;
                }
                Err(e) => {
                    self.status[i] = Status::Failed(format!(
                        "Couldn't register it. Another app may be using {combo}. ({e})"
                    ));
                }
            }
        }
    }

    /// Shortcuts pressed since the last call.
    pub fn poll(&self) -> Vec<Action> {
        let mut out = Vec::new();
        while let Ok(id) = self.rx.try_recv() {
            if let Some(a) = self.ids.get(&id) {
                out.push(*a);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_all_valid_and_distinct() {
        let d = defaults();
        for i in 0..4 {
            assert!(Combo::parse(&d[i]).is_ok(), "{}", d[i]);
            assert_eq!(problem(&d, i), None);
        }
    }

    #[test]
    fn parsing_is_forgiving_and_normalised() {
        let c = Combo::parse("alt + ctrl + p").unwrap();
        assert_eq!(c.to_string(), "Ctrl+Alt+P");
        assert_eq!(Combo::parse("Shift+Ctrl+f5").unwrap().to_string(), "Ctrl+Shift+F5");
        assert_eq!(Combo::parse("Ctrl+Alt+7").unwrap().to_string(), "Ctrl+Alt+7");
    }

    #[test]
    fn risky_combos_are_refused() {
        assert!(Combo::parse("P").is_err()); // would steal typing
        assert!(Combo::parse("Ctrl+C").is_err()); // one modifier
        assert!(Combo::parse("Shift+P").is_err());
        assert!(Combo::parse("Ctrl+Alt+Del").is_err());
        assert!(Combo::parse("Ctrl+Alt+Esc").is_err());
        assert!(Combo::parse("Alt+Shift+F4").is_err());
        assert!(Combo::parse("Ctrl+Alt").is_err());
        assert!(Combo::parse("Ctrl+Alt+F13").is_err());
        assert!(Combo::parse("Ctrl+Alt+P+Q").is_err());
    }

    #[test]
    fn duplicates_are_reported() {
        let mut d = defaults();
        d[1] = d[0].clone();
        assert!(problem(&d, 1).unwrap().contains("Already used"));
        assert!(problem(&d, 0).unwrap().contains("Already used"));
    }

    #[test]
    fn every_allowed_key_maps_to_a_code() {
        for k in ('A'..='Z').chain('0'..='9') {
            assert!(code_for(&k.to_string()).is_some(), "{k}");
        }
        for n in 1..=12 {
            assert!(code_for(&format!("F{n}")).is_some(), "F{n}");
        }
        assert!(code_for("F0").is_none());
        assert!(code_for("Space").is_none());
    }

    #[test]
    fn key_presses_become_combos() {
        let mods = egui::Modifiers { ctrl: true, alt: true, ..Default::default() };
        assert_eq!(Combo::from_press(mods, egui::Key::K).unwrap().to_string(), "Ctrl+Alt+K");
        assert!(Combo::from_press(mods, egui::Key::Space).is_none());
    }
}
