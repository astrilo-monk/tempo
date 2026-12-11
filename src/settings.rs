use crate::db::Db;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub focus_min: u32,
    pub short_min: u32,
    pub long_min: u32,
    pub sessions_before_long: u32,
    pub auto_advance: bool,
    pub use_24h: bool,
    pub sound: bool,
    pub dark_mode: bool,
    pub world_clocks: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            focus_min: 25,
            short_min: 5,
            long_min: 15,
            sessions_before_long: 4,
            auto_advance: true,
            use_24h: true,
            sound: true,
            dark_mode: true,
            world_clocks: vec![
                "Europe/London".into(),
                "America/New_York".into(),
                "Asia/Tokyo".into(),
            ],
        }
    }
}

impl Settings {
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
            use_24h: flag("use_24h", d.use_24h),
            sound: flag("sound", d.sound),
            dark_mode: flag("dark_mode", d.dark_mode),
            world_clocks,
        }
    }

    pub fn save(&self, db: &Db) {
        let b = |v: bool| if v { "1" } else { "0" };
        db.set_setting("focus_min", &self.focus_min.to_string());
        db.set_setting("short_min", &self.short_min.to_string());
        db.set_setting("long_min", &self.long_min.to_string());
        db.set_setting("sessions_before_long", &self.sessions_before_long.to_string());
        db.set_setting("auto_advance", b(self.auto_advance));
        db.set_setting("use_24h", b(self.use_24h));
        db.set_setting("sound", b(self.sound));
        db.set_setting("dark_mode", b(self.dark_mode));
        db.set_setting("world_clocks", &self.world_clocks.join(","));
    }
}
