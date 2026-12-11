use crate::clock::ClockView;
use crate::db::Db;
use crate::pomodoro::Pomodoro;
use crate::settings::Settings;
use crate::stats::StatsView;
use crate::stopwatch::Stopwatch;
use crate::timer::Timers;
use crate::{alert, ui};
use eframe::egui::{self, Color32};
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

    fn save_settings(&self) {
        self.settings.save(&self.db);
    }

    fn any_running(&self) -> bool {
        self.timers.any_running() || self.pomodoro.running() || self.stopwatch.running()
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
        if self.any_running() {
            ctx.request_repaint_after(Duration::from_millis(30));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);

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
                if ui.add_sized([ui.available_width(), 32.0], egui::Button::selectable(self.tab == tab, name)).clicked() {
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
            let mut changed = false;
            {
                let mut env = Env { db: &self.db, settings: &self.settings, notices: &mut notices };
                match self.tab {
                    Tab::Clock => {
                        let mut s = env.settings.clone();
                        if self.clock.ui(ui, &mut env, &mut s) {
                            changed = true;
                        }
                        if changed {
                            self.settings = s;
                        }
                    }
                    Tab::Timer => self.timers.ui(ui, &mut env),
                    Tab::Pomodoro => self.pomodoro.ui(ui, &mut env),
                    Tab::Stopwatch => self.stopwatch.ui(ui, &mut env),
                    Tab::Stats => {
                        egui::ScrollArea::vertical().show(ui, |ui| self.stats.ui(ui, &mut env));
                    }
                    Tab::Settings => {}
                }
            }
            if self.tab == Tab::Settings {
                changed |= settings_ui(ui, &mut self.settings);
            }
            if changed {
                self.save_settings();
            }
            if !notices.is_empty() {
                self.banner = Some((notices.join("  "), Instant::now()));
            }
        });
    }
}

fn settings_ui(ui: &mut egui::Ui, s: &mut Settings) -> bool {
    let mut changed = false;
    ui.add_space(12.0);
    ui.label(egui::RichText::new("Pomodoro").size(16.0));
    egui::Grid::new("pomo_settings").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
        for (label, value, range) in [
            ("Focus (minutes)", &mut s.focus_min, 1..=180),
            ("Short break (minutes)", &mut s.short_min, 1..=60),
            ("Long break (minutes)", &mut s.long_min, 1..=120),
            ("Focus sessions before a long break", &mut s.sessions_before_long, 1..=12),
        ] {
            ui.label(label);
            changed |= ui.add(egui::DragValue::new(value).range(range)).changed();
            ui.end_row();
        }
    });
    changed |= ui.checkbox(&mut s.auto_advance, "Start the next phase automatically").changed();
    ui.add_space(12.0);
    ui.label(egui::RichText::new("General").size(16.0));
    changed |= ui.checkbox(&mut s.sound, "Play a sound when a timer or phase ends").changed();
    changed |= ui.checkbox(&mut s.dark_mode, "Dark mode").changed();
    changed |= ui.checkbox(&mut s.use_24h, "24-hour clock").changed();
    ui.add_space(12.0);
    ui::dim(ui, &format!("Your data is stored in {}", crate::db::data_dir().display()));
    changed
}
