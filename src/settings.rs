use crate::audio::Source;
use crate::db::Db;
use crate::sound::SoundKind;
use crate::style::{ASCII_SIZES, Ascii, AsciiSet, COLORS, Look, Style};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub focus_min: u32,
    pub short_min: u32,
    pub long_min: u32,
    pub sessions_before_long: u32,
    pub auto_advance: bool,
    /// Offer to add a note when a focus session ends.
    pub ask_note: bool,
    /// Daily focus target in minutes. Zero means none.
    pub focus_target_min: u32,
    pub use_24h: bool,
    pub sound: bool,
    pub sound_kind: SoundKind,
    pub sound_volume: u32,
    /// Path to a WAV file, used when the sound is "My own WAV file".
    pub sound_file: String,
    pub dark_mode: bool,
    /// Sound-reactive ripple background (listens to the PC's audio while on).
    pub visualizer: bool,
    /// Index into `style::COLORS`.
    pub vis_color: usize,
    pub vis_look: Look,
    /// How bold the ripples are, 0 to 100.
    pub vis_strength: u32,
    pub vis_ascii: Ascii,
    /// React only to the apps in `vis_apps` instead of all sound.
    pub vis_only_apps: bool,
    /// Program names in lower case, such as `spotify.exe`.
    pub vis_apps: Vec<String>,
    pub world_clocks: Vec<String>,
    /// Closing the window keeps Tempo running in the tray (when there is a tray).
    pub keep_running: bool,
    /// Pop up a desktop notification when a timer or session ends.
    pub notify: bool,
    /// Global keyboard shortcuts on or off.
    pub hotkeys_on: bool,
    /// One shortcut per `hotkeys::Action`, as text like "Ctrl+Alt+P".
    pub hotkeys: [String; 4],
    /// Keep the mini timer above other windows.
    pub mini_on_top: bool,
    /// When Tempo starts with Windows, start out hidden in the tray.
    pub start_hidden: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            focus_min: 25,
            short_min: 5,
            long_min: 15,
            sessions_before_long: 4,
            auto_advance: true,
            ask_note: true,
            focus_target_min: 0,
            use_24h: true,
            sound: true,
            sound_kind: SoundKind::Chime,
            sound_volume: 70,
            sound_file: String::new(),
            dark_mode: true,
            visualizer: false,
            vis_color: 2,
            vis_look: Look::Glow,
            vis_strength: 60,
            vis_ascii: Ascii::default(),
            vis_only_apps: false,
            vis_apps: Vec::new(),
            world_clocks: vec![
                "Europe/London".into(),
                "America/New_York".into(),
                "Asia/Tokyo".into(),
            ],
            keep_running: true,
            notify: true,
            hotkeys_on: true,
            hotkeys: crate::hotkeys::defaults(),
            mini_on_top: true,
            start_hidden: true,
        }
    }
}

impl Settings {
    /// Whose sound the ripples should follow.
    pub fn source(&self) -> Source {
        if self.vis_only_apps {
            Source::Apps(self.vis_apps.clone())
        } else {
            Source::Everything
        }
    }

    /// How the visualizer should draw.
    pub fn style(&self) -> Style {
        let (_, low, high) = COLORS[self.vis_color.min(COLORS.len() - 1)];
        Style {
            low,
            high,
            look: self.vis_look,
            dark: self.dark_mode,
            strength: self.vis_strength as f32 / 100.0,
            ascii: self.vis_ascii,
        }
    }

    pub fn load(db: &Db) -> Self {
        let d = Self::default();
        let num = |k: &str, def: u32| {
            db.get_setting(k)
                .and_then(|v| v.parse().ok())
                .filter(|v| *v > 0)
                .unwrap_or(def)
        };
        let flag = |k: &str, def: bool| {
            db.get_setting(k).map(|v| v == "1").unwrap_or(def)
        };
        let world_clocks = db
            .get_setting("world_clocks")
            .map(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or(d.world_clocks.clone());
        Self {
            focus_min: num("focus_min", d.focus_min),
            short_min: num("short_min", d.short_min),
            long_min: num("long_min", d.long_min),
            sessions_before_long: num("sessions_before_long", d.sessions_before_long),
            auto_advance: flag("auto_advance", d.auto_advance),
            ask_note: flag("ask_note", d.ask_note),
            focus_target_min: num("focus_target_min", 0),
            use_24h: flag("use_24h", d.use_24h),
            sound: flag("sound", d.sound),
            sound_kind: db
                .get_setting("sound_kind")
                .and_then(|v| SoundKind::from_key(&v))
                .unwrap_or(d.sound_kind),
            sound_volume: db
                .get_setting("sound_volume")
                .and_then(|v| v.parse::<u32>().ok())
                .map(|v| v.min(100))
                .unwrap_or(d.sound_volume),
            sound_file: db.get_setting("sound_file").unwrap_or_default(),
            dark_mode: flag("dark_mode", d.dark_mode),
            visualizer: flag("visualizer", d.visualizer),
            vis_look: db
                .get_setting("vis_look")
                .and_then(|v| Look::from_key(&v))
                .unwrap_or(d.vis_look),
            vis_strength: db
                .get_setting("vis_strength")
                .and_then(|v| v.parse::<u32>().ok())
                .map(|v| v.min(100))
                .unwrap_or(d.vis_strength),
            vis_ascii: Ascii {
                set: db
                    .get_setting("vis_ascii_set")
                    .and_then(|v| AsciiSet::from_name(&v))
                    .unwrap_or_default(),
                size: num("vis_ascii_size", d.vis_ascii.size).clamp(*ASCII_SIZES.start(), *ASCII_SIZES.end()),
                columns: flag("vis_ascii_columns", false),
            },
            vis_only_apps: flag("vis_only_apps", d.vis_only_apps),
            vis_apps: db
                .get_setting("vis_apps")
                .map(|v| v.split('|').filter(|s| !s.is_empty()).map(String::from).collect())
                .unwrap_or_default(),
            vis_color: db
                .get_setting("vis_color")
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| *v < COLORS.len())
                .unwrap_or(d.vis_color),
            world_clocks,
            keep_running: flag("keep_running", d.keep_running),
            notify: flag("notify", d.notify),
            hotkeys_on: flag("hotkeys_on", d.hotkeys_on),
            hotkeys: load_hotkeys(db.get_setting("hotkeys")),
            mini_on_top: flag("mini_on_top", d.mini_on_top),
            start_hidden: flag("start_hidden", d.start_hidden),
        }
    }

    pub fn save(&self, db: &Db) {
        let b = |v: bool| if v { "1" } else { "0" };
        db.set_setting("focus_min", &self.focus_min.to_string());
        db.set_setting("ask_note", b(self.ask_note));
        db.set_setting("focus_target_min", &self.focus_target_min.to_string());
        db.set_setting("short_min", &self.short_min.to_string());
        db.set_setting("long_min", &self.long_min.to_string());
        db.set_setting("sessions_before_long", &self.sessions_before_long.to_string());
        db.set_setting("auto_advance", b(self.auto_advance));
        db.set_setting("use_24h", b(self.use_24h));
        db.set_setting("sound", b(self.sound));
        db.set_setting("sound_kind", self.sound_kind.key());
        db.set_setting("sound_volume", &self.sound_volume.to_string());
        db.set_setting("sound_file", &self.sound_file);
        db.set_setting("dark_mode", b(self.dark_mode));
        db.set_setting("visualizer", b(self.visualizer));
        db.set_setting("vis_color", &self.vis_color.to_string());
        db.set_setting("vis_look", self.vis_look.key());
        db.set_setting("vis_strength", &self.vis_strength.to_string());
        db.set_setting("vis_ascii_set", self.vis_ascii.set.name());
        db.set_setting("vis_ascii_size", &self.vis_ascii.size.to_string());
        db.set_setting("vis_ascii_columns", b(self.vis_ascii.columns));
        db.set_setting("vis_only_apps", b(self.vis_only_apps));
        db.set_setting("vis_apps", &self.vis_apps.join("|"));
        db.set_setting("world_clocks", &self.world_clocks.join(","));
        db.set_setting("keep_running", b(self.keep_running));
        db.set_setting("notify", b(self.notify));
        db.set_setting("hotkeys_on", b(self.hotkeys_on));
        db.set_setting("hotkeys", &self.hotkeys.join("|"));
        db.set_setting("mini_on_top", b(self.mini_on_top));
        db.set_setting("start_hidden", b(self.start_hidden));
    }
}

/// Reads the saved shortcuts; anything missing or unreadable falls back to the
/// default for that action. Text that doesn't parse is kept as typed so the
/// Settings page can point at it instead of silently changing it.
fn load_hotkeys(saved: Option<String>) -> [String; 4] {
    let mut out = crate::hotkeys::defaults();
    if let Some(v) = saved {
        for (slot, part) in out.iter_mut().zip(v.split('|')) {
            if !part.trim().is_empty() {
                *slot = part.trim().to_string();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ripple_choices_survive_a_restart() {
        let db = Db::open_memory().unwrap();
        let mut s = Settings::load(&db);
        s.vis_only_apps = true;
        s.vis_apps = vec!["spotify.exe".into(), "youtube music.exe".into()];
        s.vis_look = Look::Ascii;
        s.vis_strength = 85;
        s.vis_ascii = Ascii { set: AsciiSet::Blocks, size: 18, columns: true };
        s.save(&db);
        assert_eq!(Settings::load(&db), s);
        assert_eq!(s.source(), Source::Apps(s.vis_apps.clone()));
    }

    #[test]
    fn desktop_choices_survive_a_restart() {
        let db = Db::open_memory().unwrap();
        let mut s = Settings::load(&db);
        // Defaults: tray and notifications on, shortcuts on.
        assert!(s.keep_running && s.notify && s.hotkeys_on && s.mini_on_top && s.start_hidden);
        assert_eq!(s.hotkeys, crate::hotkeys::defaults());
        s.keep_running = false;
        s.notify = false;
        s.hotkeys_on = false;
        s.mini_on_top = false;
        s.start_hidden = false;
        s.hotkeys[2] = "Ctrl+Shift+F9".into();
        s.save(&db);
        assert_eq!(Settings::load(&db), s);
    }

    #[test]
    fn partly_saved_shortcuts_fall_back_to_defaults() {
        let got = load_hotkeys(Some("Ctrl+Alt+K||".into()));
        let d = crate::hotkeys::defaults();
        assert_eq!(got[0], "Ctrl+Alt+K");
        assert_eq!(&got[1..], &d[1..]);
    }
}
