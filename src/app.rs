use crate::clock::ClockView;
use crate::db::Db;
use crate::pomodoro::Pomodoro;
use crate::settings::Settings;
use crate::stats::StatsView;
use crate::stopwatch::Stopwatch;
use crate::timer::Timers;
use crate::{alert, ui};
use crate::util::fmt_bytes;
use chrono::Local;
use eframe::egui::{self, Color32, Key, Modifiers, vec2};
use std::time::{Duration, Instant};

/// What the tools need from the app while ticking or drawing.
pub struct Env<'a> {
    pub db: &'a Db,
    pub settings: &'a Settings,
    pub notices: &'a mut Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Clock,
    Timer,
    Pomodoro,
    Stopwatch,
    Stats,
    Settings,
}

pub struct App {
    db: Db,
    settings: Settings,
    tab: Tab,
    clock: ClockView,
    timers: Timers,
    pomodoro: Pomodoro,
    stopwatch: Stopwatch,
    stats: StatsView,
    banner: Option<(String, Instant)>,
    themed: Option<bool>,
    save_due: Option<Instant>,
    title: String,
    confirm_clear: bool,
}

impl App {
    pub fn new(db: Db) -> Self {
        let settings = Settings::load(&db);
        let pomodoro = Pomodoro::new(&settings);
        Self {
            db,
            settings,
            tab: Tab::Pomodoro,
            clock: ClockView::default(),
            timers: Timers::default(),
            pomodoro,
            stopwatch: Stopwatch::default(),
            stats: StatsView::default(),
            banner: None,
            themed: None,
            save_due: None,
            title: String::new(),
            confirm_clear: false,
        }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.themed == Some(self.settings.dark_mode) {
            return;
        }
        let mut visuals = if self.settings.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.selection.bg_fill = ui::ACCENT;
        visuals.selection.stroke.color = Color32::WHITE;
        ctx.set_visuals(visuals);
        ctx.global_style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
        });
        self.themed = Some(self.settings.dark_mode);
    }

    /// Settings are saved shortly after the last change, so dragging a value
    /// doesn't write to disk on every frame.
    fn save_settings_soon(&mut self) {
        self.save_due = Some(Instant::now() + Duration::from_millis(400));
    }

    fn save_settings_now(&mut self) {
        self.save_due = None;
        self.settings.save(&self.db);
    }

    /// Window title: the live countdown when something is running.
    fn window_title(&self) -> String {
        match self.pomodoro.title_text().or_else(|| self.timers.title_text()) {
            Some(t) => format!("{t} - Tempo"),
            None => "Tempo".to_string(),
        }
    }

    /// How long the app can sleep before something on screen needs to change.
    /// `None` means nothing is ticking, so no redraw is needed until you touch it.
    fn next_wake(&self) -> Option<Duration> {
        let mut wake: Vec<Duration> = Vec::new();
        wake.extend(self.pomodoro.next_wake());
        wake.extend(self.timers.next_wake());
        if self.stopwatch.running() && self.tab == Tab::Stopwatch {
            wake.push(Duration::from_millis(33));
        }
        if self.tab == Tab::Clock {
            let ms = 1000 - Local::now().timestamp_subsec_millis() as u64;
            wake.push(Duration::from_millis(ms + 8));
        }
        if let Some(t) = self.save_due {
            wake.push(t.saturating_duration_since(Instant::now()));
        }
        if let Some((_, at)) = &self.banner {
            wake.push(Duration::from_secs(60).saturating_sub(at.elapsed()));
        }
        wake.into_iter().min().map(|d| d.max(Duration::from_millis(10)))
    }

    /// Runs when the window closes: keep settings and any focus time in progress.
    fn shutdown(&mut self) {
        if self.save_due.is_some() {
            self.save_settings_now();
        }
        self.pomodoro.on_exit(&self.db);
    }

    /// Ctrl+1..5 switch tabs. Space starts or pauses the Pomodoro and stopwatch,
    /// and L takes a lap, but only when you aren't typing in a text field.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let tab = self.tab;
        let mut go: Option<Tab> = None;
        let (mut space, mut lap) = (false, false);
        ctx.input_mut(|i| {
            for (key, t) in [
                (Key::Num1, Tab::Clock),
                (Key::Num2, Tab::Timer),
                (Key::Num3, Tab::Pomodoro),
                (Key::Num4, Tab::Stopwatch),
                (Key::Num5, Tab::Stats),
            ] {
                if i.consume_key(Modifiers::COMMAND, key) {
                    go = Some(t);
                }
            }
            if !typing {
                space = i.consume_key(Modifiers::NONE, Key::Space);
                lap = i.consume_key(Modifiers::NONE, Key::L);
            }
        });
        if let Some(t) = go {
            self.tab = t;
            if t == Tab::Stats {
                self.stats.invalidate();
            }
        }
        match tab {
            Tab::Pomodoro if space => self.pomodoro.toggle(),
            Tab::Stopwatch if space => self.stopwatch.toggle(),
            Tab::Stopwatch if lap => self.stopwatch.lap(),
            _ => {}
        }
    }
}

impl eframe::App for App {
    // Runs every frame even when the window is minimised, so timers keep time.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut notices = Vec::new();
        {
            let mut env = Env { db: &self.db, settings: &self.settings, notices: &mut notices };
            self.pomodoro.tick(&mut env);
            self.timers.tick(&mut env);
        }
        if !notices.is_empty() {
            if self.settings.sound {
                alert::chime();
            }
            alert::attention(ctx);
            self.stats.invalidate();
            self.banner = Some((notices.join("  "), Instant::now()));
        }
        if self.save_due.map(|t| Instant::now() >= t).unwrap_or(false) {
            self.save_settings_now();
        }
        let title = self.window_title();
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        // Sleep until something on screen actually changes, instead of redrawing
        // dozens of times a second. This is what keeps CPU use near zero.
        if let Some(wake) = self.next_wake() {
            ctx.request_repaint_after(wake);
        }
    }

    #[cfg(feature = "glow")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }

    #[cfg(not(feature = "glow"))]
    fn on_exit(&mut self) {
        self.shutdown();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.handle_shortcuts(&ctx);
        if self.tab != Tab::Stats {
            self.stats.release();
        }

        if let Some((_, at)) = &self.banner {
            if at.elapsed() > Duration::from_secs(60) {
                self.banner = None;
            }
        }

        egui::Panel::left("nav").exact_size(150.0).resizable(false).show(ui, |ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Tempo").size(18.0));
            ui.add_space(10.0);
            for (tab, name) in [
                (Tab::Clock, "Clock"),
                (Tab::Timer, "Timer"),
                (Tab::Pomodoro, "Pomodoro"),
                (Tab::Stopwatch, "Stopwatch"),
                (Tab::Stats, "Stats"),
            ] {
                let resp = ui.add_sized(
                    [ui.available_width(), 32.0],
                    egui::Button::selectable(self.tab == tab, name),
                );
                let running = match tab {
                    Tab::Timer => self.timers.any_running(),
                    Tab::Pomodoro => self.pomodoro.running(),
                    Tab::Stopwatch => self.stopwatch.running(),
                    _ => false,
                };
                if running {
                    ui.painter()
                        .circle_filled(resp.rect.right_center() - vec2(14.0, 0.0), 4.0, ui::BREAK);
                }
                if resp.clicked() {
                    self.tab = tab;
                    if tab == Tab::Stats {
                        self.stats.invalidate();
                    }
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add_space(8.0);
                if ui
                    .add_sized([ui.available_width(), 32.0], egui::Button::selectable(self.tab == Tab::Settings, "Settings"))
                    .clicked()
                {
                    self.tab = Tab::Settings;
                }
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if !self.db.persistent {
                ui.label(
                    egui::RichText::new(
                        "Couldn't open your history file, so this session won't be saved.",
                    )
                    .color(ui::WARNING),
                );
            }
            if let Some((msg, _)) = self.banner.clone() {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .stroke(egui::Stroke::new(1.0, ui::ACCENT))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(msg);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Dismiss").clicked() {
                                    self.banner = None;
                                }
                            });
                        });
                    });
            }

            let mut notices = Vec::new();
            let mut s = self.settings.clone();
            {
                let mut env = Env { db: &self.db, settings: &self.settings, notices: &mut notices };
                match self.tab {
                    Tab::Clock => self.clock.ui(ui, &mut s),
                    Tab::Timer => self.timers.ui(ui, &mut env),
                    Tab::Pomodoro => self.pomodoro.ui(ui, &mut env, &mut s),
                    Tab::Stopwatch => self.stopwatch.ui(ui, &mut env),
                    Tab::Stats => {
                        egui::ScrollArea::vertical().show(ui, |ui| self.stats.ui(ui, &mut env));
                    }
                    Tab::Settings => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            settings_ui(ui, &mut s, env.db, &mut self.confirm_clear, &mut self.stats)
                        });
                    }
                }
            }
            if s != self.settings {
                self.settings = s;
                self.save_settings_soon();
            }
            if !notices.is_empty() {
                self.banner = Some((notices.join("  "), Instant::now()));
            }
        });
    }
}

fn settings_ui(
    ui: &mut egui::Ui,
    s: &mut Settings,
    db: &Db,
    confirm_clear: &mut bool,
    stats: &mut StatsView,
) {
    ui.add_space(12.0);
    ui.label(egui::RichText::new("Pomodoro").size(16.0));
    egui::Grid::new("pomo_settings").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
        for (label, value, range) in [
            ("Focus (minutes)", &mut s.focus_min, 1..=240),
            ("Short break (minutes)", &mut s.short_min, 1..=60),
            ("Long break (minutes)", &mut s.long_min, 1..=120),
            ("Focus sessions before a long break", &mut s.sessions_before_long, 1..=12),
        ] {
            ui.label(label);
            ui.add(egui::DragValue::new(value).range(range));
            ui.end_row();
        }
    });
    ui.checkbox(&mut s.auto_advance, "Start the next phase automatically");

    ui.add_space(12.0);
    ui.label(egui::RichText::new("General").size(16.0));
    ui.checkbox(&mut s.sound, "Play a sound when a timer or phase ends");
    ui.checkbox(&mut s.dark_mode, "Dark mode");
    ui.checkbox(&mut s.use_24h, "24-hour clock");

    ui.add_space(12.0);
    ui.label(egui::RichText::new("Storage").size(16.0));
    let count = db.session_count();
    let size: u64 = ["", "-wal", "-shm"]
        .iter()
        .filter_map(|suffix| {
            let mut name = crate::db::db_path().into_os_string();
            name.push(suffix);
            std::fs::metadata(name).ok().map(|m| m.len())
        })
        .sum();
    ui::dim(
        ui,
        &format!(
            "{} saved session{} using {} on disk.",
            count,
            if count == 1 { "" } else { "s" },
            fmt_bytes(size)
        ),
    );
    ui::dim(ui, &format!("Location: {}", crate::db::data_dir().display()));
    ui.horizontal(|ui| {
        if ui.button("Open data folder").clicked() {
            open_folder(&crate::db::data_dir());
        }
        if !*confirm_clear {
            if ui.button("Delete all history").clicked() {
                *confirm_clear = true;
            }
        }
    });
    if *confirm_clear {
        ui.label(
            egui::RichText::new(format!("Delete all {count} sessions? This can't be undone."))
                .color(ui::DANGER),
        );
        ui.horizontal(|ui| {
            if ui.button("Yes, delete everything").clicked() {
                db.clear_sessions();
                stats.invalidate();
                *confirm_clear = false;
            }
            if ui.button("Keep my history").clicked() {
                *confirm_clear = false;
            }
        });
    }

    ui.add_space(12.0);
    ui.label(egui::RichText::new("Keyboard shortcuts").size(16.0));
    egui::Grid::new("shortcuts").num_columns(2).spacing([20.0, 6.0]).show(ui, |ui| {
        for (keys, what) in [
            ("Ctrl + 1 to 5", "Switch between Clock, Timer, Pomodoro, Stopwatch and Stats"),
            ("Space", "Start or pause the Pomodoro or stopwatch (when not typing)"),
            ("L", "Take a lap on the stopwatch"),
        ] {
            ui.label(egui::RichText::new(keys).monospace());
            ui::dim(ui, what);
            ui.end_row();
        }
    });
}

/// Opens a folder in the system file manager.
fn open_folder(path: &std::path::Path) {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    let _ = std::process::Command::new(program).arg(path).spawn();
}
