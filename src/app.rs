use crate::apps::{self, AppInfo};
use crate::clock::ClockView;
use crate::db::{Db, Session};
use crate::glance::{Glance, Tool};
use crate::hotkeys::{self, Action, Combo, Hotkeys};
use crate::mini::Mini;
use crate::tray::{Command, Tray};
use crate::pomodoro::Pomodoro;
use crate::settings::Settings;
use crate::sound::SoundKind;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use crate::stats::StatsView;
use crate::stopwatch::Stopwatch;
use crate::timer::Timers;
use crate::visualizer::{self, Look, Status, Style, Visualizer};
use crate::update::{self, Updater};
use crate::{alert, notify, sound, startup, ui};
use crate::util::{fmt_bytes, fmt_total};
use chrono::Local;
use eframe::egui::{self, Color32, Key, Modifiers, Sense, vec2};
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
    Ripples,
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
    sounds: SoundPicker,
    visual: Visualizer,
    picker: AppPicker,
    tray: Tray,
    hotkeys: Hotkeys,
    mini: Mini,
    desktop: Desktop,
    /// True once the user really chose to quit, so closing isn't intercepted.
    quitting: bool,
    /// Showing "a timer is still running, quit anyway?".
    confirm_quit: bool,
    /// The window is hidden in the tray.
    hidden: bool,
    told_tray: bool,
    updater: Updater,
    note: Option<NoteDraft>,
}

/// What the Desktop card in Settings needs besides the settings themselves.
struct Desktop {
    startup: startup::State,
    /// Which shortcut is waiting for a key press.
    recording: Option<usize>,
    message: Option<String>,
    status: [hotkeys::Status; 4],
    tray: bool,
    hotkeys_unavailable: Option<String>,
}

/// The "what did you get done?" box.
struct NoteDraft {
    id: i64,
    title: String,
    text: String,
}

impl NoteDraft {
    fn new(s: &Session) -> Self {
        let task = if s.label.is_empty() { &s.kind } else { &s.label };
        Self {
            id: s.id,
            title: format!("{task}, {}", fmt_total(s.duration_secs)),
            text: s.note.clone(),
        }
    }
}

/// State of the app list on the Ripples screen.
#[derive(Default)]
struct AppPicker {
    found: Vec<AppInfo>,
    /// Set while the list is being read on its own thread.
    pending: Option<Receiver<Vec<AppInfo>>>,
    scanned: Option<Instant>,
    typed: String,
}

impl AppPicker {
    const EVERY: Duration = Duration::from_secs(2);

    /// Keeps the list fresh while the screen is open.
    fn refresh(&mut self) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(found) => self.found = found,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
        if self.scanned.is_none_or(|t| t.elapsed() >= Self::EVERY) {
            self.scanned = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(apps::scan());
            });
            self.pending = Some(rx);
        }
    }

    fn next_wake(&self) -> Duration {
        if self.pending.is_some() { Duration::from_millis(100) } else { Self::EVERY }
    }
}

/// State of the "add your own sound" controls in Settings.
#[derive(Default)]
struct SoundPicker {
    /// Names of the sounds you have added (read when Settings opens).
    files: Vec<String>,
    loaded: bool,
    /// Set while the file chooser is open on its own thread.
    pending: Option<Receiver<Result<Option<PathBuf>, String>>>,
    message: Option<String>,
}

impl SoundPicker {
    fn refresh(&mut self) {
        self.files = sound::list_custom();
        self.loaded = true;
    }

    fn start(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(sound::pick_file());
        });
        self.pending = Some(rx);
        self.message = None;
    }

    /// Checks whether the chooser has finished. Returns the name of a newly
    /// added sound.
    fn poll(&mut self) -> Option<String> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("The file chooser closed unexpectedly.".into()),
        };
        self.pending = None;
        match result {
            Ok(Some(path)) => match sound::add_custom(&path) {
                Ok(name) => {
                    self.refresh();
                    self.message = Some(format!("Added {name}."));
                    return Some(name);
                }
                Err(e) => self.message = Some(e),
            },
            Ok(None) => {}
            Err(e) => self.message = Some(e),
        }
        None
    }
}

impl App {
    /// `background` is true when launched with `--background` (at sign-in): start
    /// out of the way in the tray, if there is one.
    pub fn new(db: Db, ctx: &egui::Context, background: bool, primary: bool) -> Self {
        let settings = Settings::load(&db);
        let pomodoro = Pomodoro::new(&settings);
        let tray = Tray::new(ctx);
        let hotkeys = Hotkeys::new(ctx);
        let hidden = background && tray.available();
        if background && !hidden {
            // Started invisible but there is no tray to open it from.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        let mut startup_state = startup::state();
        if startup_state.enabled && startup_state.stale {
            // Tempo was moved or updated: point the entry at this copy.
            let _ = startup::set(true, startup_state.hidden);
            startup_state = startup::state();
        }
        ctx.request_repaint();
        let mut pomodoro = pomodoro;
        if primary {
            pomodoro.open_saved(&db);
        }
        Self {
            tray,
            hotkeys,
            mini: Mini::default(),
            desktop: Desktop {
                startup: startup_state,
                recording: None,
                message: None,
                status: [hotkeys::Status::Off, hotkeys::Status::Off, hotkeys::Status::Off, hotkeys::Status::Off],
                tray: false,
                hotkeys_unavailable: None,
            },
            quitting: false,
            confirm_quit: false,
            hidden,
            told_tray: false,
            updater: Updater::new(),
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
            sounds: SoundPicker::default(),
            visual: Visualizer::default(),
            picker: AppPicker::default(),
            note: None,
        }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.themed == Some(self.settings.dark_mode) {
            return;
        }
        ui::theme(ctx, self.settings.dark_mode);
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
        wake.extend(self.visual.next_wake());
        if self.tab == Tab::Ripples && self.settings.vis_only_apps {
            wake.push(self.picker.next_wake());
        }
        if self.sounds.pending.is_some() {
            wake.push(Duration::from_millis(200));
        }
        if self.mini.open {
            // Keeps the mini timer's seconds moving (stopwatch: smoothly).
            wake.push(if self.stopwatch.running() { Duration::from_millis(100) } else { Duration::from_millis(250) });
        }
        if let Some(t) = self.save_due {
            wake.push(t.saturating_duration_since(Instant::now()));
        }
        if let Some((_, at)) = &self.banner {
            wake.push(Duration::from_secs(60).saturating_sub(at.elapsed()));
        }
        wake.into_iter().min().map(|d| d.max(Duration::from_millis(10)))
    }

    /// Whatever is most worth showing right now: a running Pomodoro, then a
    /// running timer, then the stopwatch, then a paused session.
    fn glance(&self) -> Option<Glance> {
        let pomo = self.pomodoro.glance();
        let running = |g: &Option<Glance>| g.as_ref().is_some_and(|g| g.running);
        if running(&pomo) {
            return pomo;
        }
        let timer = self.timers.glance();
        if timer.is_some() {
            return timer;
        }
        let watch = self.stopwatch.glance();
        if running(&watch) {
            return watch;
        }
        pomo.or(watch)
    }

    fn anything_running(&self) -> bool {
        self.pomodoro.running() || self.timers.any_running() || self.stopwatch.running()
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        if self.tray.available() {
            self.hidden = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        } else {
            // Without a tray there would be no way back, so just minimise.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }

    /// Start, pause or resume whatever `glance` says is in charge.
    fn toggle_run(&mut self, ctx: &egui::Context) {
        match self.glance().map(|g| g.tool) {
            Some(Tool::Pomodoro) => self.pomodoro.toggle(),
            Some(Tool::Timer) => {
                self.timers.toggle_active();
            }
            Some(Tool::Stopwatch) => self.stopwatch.toggle(),
            None if self.timers.has_paused() => {
                self.timers.toggle_active();
            }
            None => {
                self.pomodoro.toggle();
                if !self.pomodoro.running() {
                    // A focus session needs a task name first.
                    self.tab = Tab::Pomodoro;
                    self.banner = Some((
                        "Write what you're working on, then press the shortcut again.".into(),
                        Instant::now(),
                    ));
                    self.show_window(ctx);
                }
            }
        }
        self.stats.invalidate();
    }

    /// Ends the session or timer in charge. The stopwatch just pauses, so its
    /// time isn't thrown away by a stray key press.
    fn stop_run(&mut self) {
        match self.glance().map(|g| g.tool) {
            Some(Tool::Pomodoro) => {
                let mut notices = Vec::new();
                let mut env = Env { db: &self.db, settings: &self.settings, notices: &mut notices };
                self.pomodoro.cancel(&mut env);
                if !notices.is_empty() {
                    self.banner = Some((notices.join("  "), Instant::now()));
                }
            }
            Some(Tool::Timer) => {
                self.timers.stop_active();
            }
            Some(Tool::Stopwatch) => self.stopwatch.pause(),
            None => {}
        }
        self.stats.invalidate();
    }

    fn run_command(&mut self, ctx: &egui::Context, cmd: Command) {
        match cmd {
            Command::ShowWindow => self.show_window(ctx),
            Command::ToggleWindow => {
                let away = self.hidden || ctx.input(|i| i.viewport().minimized == Some(true));
                if away {
                    self.show_window(ctx);
                } else {
                    self.hide_window(ctx);
                }
            }
            Command::ToggleRun => self.toggle_run(ctx),
            Command::StopRun => self.stop_run(),
            Command::ToggleMini => self.mini.toggle(),
            Command::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        ctx.request_repaint();
    }

    /// Automatic update check (only if switched on, about weekly) and its result.
    fn drive_updates(&mut self, ctx: &egui::Context) {
        let today = i64::from(chrono::Datelike::num_days_from_ce(&Local::now().date_naive()));
        if !self.updater.auto_done {
            self.updater.auto_done = true;
            if update::auto_due(self.settings.update_check, self.settings.update_last, today) {
                self.settings.update_last = today;
                self.save_settings_soon();
                self.updater.check(ctx);
            }
        }
        if self.updater.poll() && !self.updater.announced {
            if let update::State::Available { version, .. } = &self.updater.state {
                self.updater.announced = true;
                self.banner = Some((
                    format!("Tempo {version} is available. See Settings, About."),
                    Instant::now(),
                ));
            }
        }
    }

    /// Tray menu clicks and global shortcuts. Runs from `logic`, so it still
    /// works while the window is hidden.
    fn drive_native(&mut self, ctx: &egui::Context) {
        self.hotkeys.sync(
            self.settings.hotkeys_on && self.desktop.recording.is_none(),
            &self.settings.hotkeys,
        );
        self.desktop.status = self.hotkeys.status.clone();
        self.desktop.hotkeys_unavailable = self.hotkeys.unavailable.clone();
        self.desktop.tray = self.tray.available();

        let mut cmds = self.tray.poll();
        for a in self.hotkeys.poll() {
            cmds.push(match a {
                Action::ToggleRun => Command::ToggleRun,
                Action::StopRun => Command::StopRun,
                Action::ToggleWindow => Command::ToggleWindow,
                Action::ToggleMini => Command::ToggleMini,
            });
        }
        for c in cmds {
            self.run_command(ctx, c);
        }
        let glance = self.glance();
        self.tray.update(glance.as_ref());
        // The mini timer is drawn by `ui`, which doesn't run for a hidden
        // window, so ask for one painted frame to get it onto the screen.
        if self.mini.open && !self.mini.created && self.hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }

    /// The close button: hide to the tray, or ask first if a timer would be lost.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if self.quitting || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.tray.available() && self.settings.keep_running {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window(ctx);
            if !self.told_tray {
                self.told_tray = true;
                if self.settings.notify {
                    notify::show(
                        "Tempo is still running",
                        "It's in the system tray. Click the icon to open it, or right-click and choose Quit.",
                    );
                }
            }
        } else if self.anything_running() && !self.confirm_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_quit = true;
            self.show_window(ctx);
        }
    }

    fn quit_prompt(&mut self, ctx: &egui::Context) {
        if !self.confirm_quit {
            return;
        }
        let mut quit = false;
        let modal = egui::Modal::new(egui::Id::unique("quit_modal")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(egui::RichText::new("Quit Tempo?").size(18.0));
            ui.add_space(6.0);
            ui.label("Something is still running. Quitting stops it. Focus time you've put in is saved.");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Quit Tempo").clicked() {
                    quit = true;
                }
                if ui.button("Keep it open").clicked() {
                    self.confirm_quit = false;
                }
            });
        });
        if modal.should_close() {
            self.confirm_quit = false;
        }
        if quit {
            self.confirm_quit = false;
            self.run_command(ctx, Command::Quit);
        }
    }

    /// Runs when the window closes: keep settings and any focus time in progress.
    fn shutdown(&mut self) {
        if self.save_due.is_some() {
            self.save_settings_now();
        }
        self.pomodoro.on_exit(&self.db);
    }

    /// Opens the note box for a session that just ended or one picked from history.
    fn collect_note_requests(&mut self) {
        if let Some(id) = self.pomodoro.take_note_request() {
            self.stats.invalidate();
            if self.settings.ask_note {
                let found = self.db.sessions_since(0).into_iter().find(|s| s.id == id);
                self.note = found.as_ref().map(NoteDraft::new);
            }
        }
        if let Some(s) = self.stats.edit_note.take() {
            self.note = Some(NoteDraft::new(&s));
        }
    }

    /// A small window in the corner. It never blocks the timer.
    fn note_box(&mut self, ctx: &egui::Context) {
        let Some(draft) = self.note.as_mut() else { return };
        let (mut save, mut close) = (false, false);
        egui::Window::new("What did you get done?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0))
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui::dim(ui, &draft.title);
                ui.add(
                    egui::TextEdit::multiline(&mut draft.text)
                        .hint_text("A line or two (optional)")
                        .desired_rows(3)
                        .char_limit(500)
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal(|ui| {
                    save = ui::primary_button(ui, true, "Save note", ui::ACCENT, vec2(90.0, 28.0)).clicked();
                    close = ui.button("Skip").clicked();
                });
            });
        if save {
            self.db.set_note(draft.id, &draft.text);
            self.stats.invalidate();
        }
        if save || close {
            self.note = None;
        }
    }

    fn ripple_style(&self) -> Style {
        Style {
            color: self.settings.vis_color,
            look: self.settings.vis_look,
            dark: self.settings.dark_mode,
            strength: self.settings.vis_strength as f32 / 100.0,
        }
    }

    /// Short description of what the ripples are doing.
    fn ripple_status(&self) -> String {
        match self.visual.status() {
            Status::Off => "Off".to_string(),
            Status::Unavailable(_) => "Unavailable".to_string(),
            Status::NoApps => "Tick an app to follow".to_string(),
            Status::Quiet if self.settings.vis_only_apps => "Waiting for your apps".to_string(),
            Status::Quiet => "Waiting for sound".to_string(),
            Status::Hearing(Some(exe)) => format!("Following {}", apps::friendly_name(&exe)),
            Status::Hearing(None) => "Following all sound".to_string(),
        }
    }

    /// Ctrl+1..6 switch tabs. Space starts or pauses the Pomodoro and stopwatch,
    /// and L takes a lap, but only when you aren't typing in a text field.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let tab = self.tab;
        let mut go: Option<Tab> = None;
        let (mut space, mut lap, mut ripples) = (false, false, false);
        ctx.input_mut(|i| {
            for (key, t) in [
                (Key::Num1, Tab::Clock),
                (Key::Num2, Tab::Timer),
                (Key::Num3, Tab::Pomodoro),
                (Key::Num4, Tab::Stopwatch),
                (Key::Num5, Tab::Stats),
                (Key::Num6, Tab::Ripples),
            ] {
                if i.consume_key(Modifiers::COMMAND, key) {
                    go = Some(t);
                }
            }
            if !typing {
                space = i.consume_key(Modifiers::NONE, Key::Space);
                lap = i.consume_key(Modifiers::NONE, Key::L);
                ripples = i.consume_key(Modifiers::NONE, Key::V);
            }
        });
        if let Some(t) = go {
            self.tab = t;
            self.pomodoro.refresh_today();
            if t == Tab::Stats {
                self.stats.invalidate();
            }
        }
        if ripples {
            self.settings.visualizer = !self.settings.visualizer;
            self.save_settings_soon();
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
        self.handle_close(ctx);
        self.drive_native(ctx);
        self.drive_updates(ctx);
        let mut notices = Vec::new();
        {
            let mut env = Env { db: &self.db, settings: &self.settings, notices: &mut notices };
            self.pomodoro.tick(&mut env);
            self.timers.tick(&mut env);
        }
        if !notices.is_empty() {
            if self.settings.sound {
                sound::play(&self.settings);
            }
            alert::attention(ctx);
            // A pop-up helps when you can't see the window: hidden, minimised
            // or behind other apps.
            let in_front = !self.hidden
                && ctx.input(|i| i.viewport().focused != Some(false) && i.viewport().minimized != Some(true));
            if self.settings.notify && !in_front {
                notify::show("Tempo", &notices.join("\n"));
            }
            self.stats.invalidate();
            self.banner = Some((notices.join("  "), Instant::now()));
        }
        self.visual.sync(self.settings.visualizer, &self.settings.source(), self.settings.vis_look, ctx);
        self.visual.tick();
        if let Some(name) = self.sounds.poll() {
            self.settings.sound_kind = SoundKind::Custom;
            self.settings.sound_file = name;
            self.save_settings_now();
        }
        if let Some(e) = sound::take_error() {
            self.sounds.message = Some(e);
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
        if self.desktop.recording.is_none() {
            self.handle_shortcuts(&ctx);
        }
        self.quit_prompt(&ctx);
        if self.tab != Tab::Stats {
            self.stats.release();
        }

        if let Some((_, at)) = &self.banner {
            if at.elapsed() > Duration::from_secs(60) {
                self.banner = None;
            }
        }

        let side = egui::Frame::new().fill(ui.visuals().extreme_bg_color).inner_margin(10.0);
        egui::Panel::left("nav").exact_size(172.0).resizable(false).frame(side).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                ui.painter().circle_stroke(r.center(), 9.0, egui::Stroke::new(4.0, ui::ACCENT));
                ui.label(egui::RichText::new("Tempo").size(19.0).strong());
            });
            ui.add_space(14.0);
            for (tab, icon, name) in [
                (Tab::Clock, ui::Icon::Clock, "Clock"),
                (Tab::Timer, ui::Icon::Timer, "Timer"),
                (Tab::Pomodoro, ui::Icon::Pomodoro, "Pomodoro"),
                (Tab::Stopwatch, ui::Icon::Stopwatch, "Stopwatch"),
                (Tab::Stats, ui::Icon::Stats, "Stats"),
                (Tab::Ripples, ui::Icon::Ripples, "Ripples"),
            ] {
                let running = match tab {
                    Tab::Timer => self.timers.any_running(),
                    Tab::Pomodoro => self.pomodoro.running(),
                    Tab::Stopwatch => self.stopwatch.running(),
                    _ => false,
                };
                if ui::nav_item(ui, icon, name, self.tab == tab, running.then_some(ui::BREAK)).clicked() {
                    self.tab = tab;
                    self.pomodoro.refresh_today();
                    if tab == Tab::Stats {
                        self.stats.invalidate();
                    }
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                if ui::nav_item(ui, ui::Icon::Settings, "Settings", self.tab == Tab::Settings, None).clicked() {
                    self.tab = Tab::Settings;
                }
                ui.add_space(8.0);
                let status = self.ripple_status();
                // A fixed-height slot: the sidebar lays out from the bottom up.
                let slot = vec2(ui.available_width(), 64.0);
                ui.allocate_ui_with_layout(slot, egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .corner_radius(10.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label("Ripples");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let mut on = self.settings.visualizer;
                                    if ui::switch(ui, &mut on).on_hover_text("Press V").changed() {
                                        self.settings.visualizer = on;
                                        self.save_settings_soon();
                                    }
                                });
                            });
                            ui.add(egui::Label::new(egui::RichText::new(status).small().weak()).truncate());
                        });
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            // Where last frame's progress ring was, if this screen has one.
            let anchor = ui.ctx().data_mut(|d| {
                let a = d.get_temp::<(egui::Pos2, f32)>(ui::ring_anchor());
                d.remove::<(egui::Pos2, f32)>(ui::ring_anchor());
                a
            });
            let anchor = anchor.filter(|_| self.tab == Tab::Pomodoro);
            // The Ripples screen shows them in its own preview instead.
            if self.tab != Tab::Ripples {
                self.visual.paint(ui.painter(), ui.max_rect(), self.ripple_style(), anchor);
            }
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
                    Tab::Pomodoro => {
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                            self.pomodoro.ui(ui, &mut env, &mut s)
                        });
                    }
                    Tab::Stopwatch => self.stopwatch.ui(ui, &mut env),
                    Tab::Stats => {
                        egui::ScrollArea::vertical().show(ui, |ui| self.stats.ui(ui, &mut env, &mut s));
                    }
                    Tab::Ripples => {
                        if s.vis_only_apps {
                            self.picker.refresh();
                        }
                        let status = self.visual.status();
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                            ui::centered_block(ui, 560.0, |ui| {
                                ripples_ui(ui, &mut s, &self.visual, status, &mut self.picker)
                            });
                        });
                    }
                    Tab::Settings => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            settings_ui(ui, &mut s, env.db, &mut self.confirm_clear, &mut self.stats, &mut self.sounds, &mut self.desktop, &mut self.updater)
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

        let mut notices = Vec::new();
        let mut env = Env { db: &self.db, settings: &self.settings, notices: &mut notices };
        self.pomodoro.recovery_box(ui.ctx(), &mut env);
        if !notices.is_empty() {
            self.banner = Some((notices.join("  "), Instant::now()));
        }
        self.collect_note_requests();
        self.note_box(ui.ctx());

        // The floating mini timer is its own small window.
        let glance = self.glance();
        let cmds = self.mini.show(&ctx, glance.as_ref(), self.settings.mini_on_top);
        for c in cmds {
            self.run_command(&ctx, c);
        }
    }
}

/// Settings card for the desktop-integration features.
fn desktop_card(ui: &mut egui::Ui, s: &mut Settings, d: &mut Desktop) {
    ui::card(ui, "Desktop", |ui| {
        // Background running
        ui.add_enabled_ui(d.tray, |ui| {
            ui.checkbox(&mut s.keep_running, "Keep running in the system tray when I close the window");
        });
        if !d.tray {
            ui::dim(ui, "No system tray here, so closing the window quits (after asking, if a timer is running).");
        }
        ui.checkbox(&mut s.notify, "Show a desktop notification when a timer or session ends");
        ui::dim(ui, "Only when Tempo isn't in front of you. Windows' own notification settings still apply.");
        ui.add_space(6.0);

        // Launch on startup
        let mut on = d.startup.enabled;
        if ui.checkbox(&mut on, "Start Tempo when I sign in").changed() {
            d.message = startup::set(on, s.start_hidden).err();
            d.startup = startup::state();
        }
        ui.add_enabled_ui(d.startup.enabled && d.tray, |ui| {
            if ui.checkbox(&mut s.start_hidden, "…and start hidden in the tray").changed() {
                d.message = startup::set(true, s.start_hidden).err();
                d.startup = startup::state();
            }
        });
        ui.add_space(6.0);

        // Global shortcuts
        ui.checkbox(&mut s.hotkeys_on, "Global keyboard shortcuts (work in any app)");
        if let Some(e) = &d.hotkeys_unavailable {
            ui.label(egui::RichText::new(format!("Shortcuts aren't available here: {e}")).color(ui::WARNING));
        }
        ui.add_enabled_ui(s.hotkeys_on, |ui| {
            egui::Grid::new("hotkey_grid").num_columns(3).spacing([14.0, 8.0]).show(ui, |ui| {
                for action in Action::ALL {
                    let i = action.index();
                    ui.label(action.label());
                    let recording = d.recording == Some(i);
                    let text = if recording { "Press the keys…".to_string() } else { s.hotkeys[i].clone() };
                    ui.horizontal(|ui| {
                        if ui.add_sized([130.0, 24.0], egui::Button::new(text).selected(recording)).clicked() {
                            d.recording = if recording { None } else { Some(i) };
                            d.message = None;
                        }
                        if ui.small_button("Reset").on_hover_text("Back to the default").clicked() {
                            s.hotkeys[i] = action.default_combo().to_string();
                            d.recording = None;
                            d.message = None;
                        }
                    });
                    match &d.status[i] {
                        hotkeys::Status::Active => {
                            ui.label(egui::RichText::new("Active").color(ui::BREAK));
                        }
                        hotkeys::Status::Failed(e) => {
                            ui.label(egui::RichText::new(crate::glance::clip(e, 60)).color(ui::DANGER))
                                .on_hover_text(e);
                        }
                        hotkeys::Status::Off => {
                            ui.label("");
                        }
                    }
                    ui.end_row();
                }
            });
        });
        // Listen for the new combo while one button is waiting.
        if let Some(i) = d.recording {
            // Modifier keys arrive as key presses too (and can share a frame with
            // the letter), so take the first press that is a usable key, or Esc.
            let press = ui.input(|inp| {
                inp.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => {
                        if *key == Key::Escape {
                            Some(None)
                        } else {
                            Combo::from_press(*modifiers, *key).map(Some)
                        }
                    }
                    _ => None,
                })
            });
            match press {
                Some(None) => d.recording = None,
                Some(Some(combo)) => {
                    let mut trial = s.hotkeys.clone();
                    trial[i] = combo.to_string();
                    // `problem` covers both an unusable combo and a duplicate.
                    match hotkeys::problem(&trial, i) {
                        None => {
                            s.hotkeys = trial;
                            d.recording = None;
                            d.message = None;
                        }
                        Some(m) => d.message = Some(m),
                    }
                }
                None => {}
            }
            ui.ctx().request_repaint();
            ui::dim(ui, "Press the new keys, or Esc to cancel. Use at least two of Ctrl, Alt, Shift.");
        }
        if let Some(m) = &d.message {
            ui.label(egui::RichText::new(m).color(ui::DANGER));
        }
        ui.add_space(6.0);
        ui.checkbox(&mut s.mini_on_top, "Keep the mini timer above other windows");
    });
}

fn settings_ui(
    ui: &mut egui::Ui,
    s: &mut Settings,
    db: &Db,
    confirm_clear: &mut bool,
    stats: &mut StatsView,
    picker: &mut SoundPicker,
    desktop: &mut Desktop,
    updater: &mut Updater,
) {
    if !picker.loaded {
        picker.refresh();
    }
    ui.add_space(8.0);
    desktop_card(ui, s, desktop);
    ui::card(ui, "Pomodoro", |ui| {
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
    ui.checkbox(&mut s.ask_note, "Offer a note when a focus session ends");
    crate::review::target_setting(ui, &mut s.focus_target_min);
    });

    ui::card(ui, "General", |ui| {
    ui.checkbox(&mut s.sound, "Play a sound when a timer or phase ends");
    ui.add_enabled_ui(s.sound, |ui| {
        let selected = if s.sound_kind == SoundKind::Custom {
            s.sound_file.clone()
        } else {
            s.sound_kind.name().to_string()
        };
        egui::Grid::new("sound_settings").num_columns(2).spacing([20.0, 8.0]).show(ui, |ui| {
            ui.label("Sound");
            egui::ComboBox::from_id_salt("sound_kind").selected_text(selected).width(240.0).height(360.0).show_ui(ui, |ui| {
                for kind in SoundKind::BUILTIN {
                    ui.selectable_value(&mut s.sound_kind, kind, kind.name());
                }
                if !picker.files.is_empty() {
                    ui.separator();
                    ui.weak("My sounds");
                    for name in &picker.files {
                        let on = s.sound_kind == SoundKind::Custom && s.sound_file == *name;
                        if ui.selectable_label(on, name).clicked() {
                            s.sound_kind = SoundKind::Custom;
                            s.sound_file = name.clone();
                        }
                    }
                }
            });
            ui.end_row();

            if s.sound_kind != SoundKind::Custom {
                ui.label("Volume");
                ui.add(egui::Slider::new(&mut s.sound_volume, 0..=100).suffix("%"));
                ui.end_row();
            }

            ui.label("");
            ui.horizontal(|ui| {
                if ui.button("Preview").clicked() {
                    sound::play(s);
                }
                let choosing = picker.pending.is_some();
                if ui.add_enabled(!choosing, egui::Button::new("Add sound\u{2026}")).clicked() {
                    picker.start();
                }
                if s.sound_kind == SoundKind::Custom && ui.button("Remove").clicked() {
                    sound::remove_custom(&s.sound_file);
                    picker.refresh();
                    picker.message = Some(format!("Removed {}.", s.sound_file));
                    s.sound_kind = SoundKind::Chime;
                    s.sound_file.clear();
                }
            });
            ui.end_row();
        });
        if picker.pending.is_some() {
            ui::dim(ui, "Choose a file in the window that opened\u{2026}");
        } else if let Some(m) = &picker.message {
            ui::dim(ui, m);
        }
        if s.sound_kind == SoundKind::Custom {
            ui::dim(ui, "Your sound plays at its own loudness, so the volume slider doesn't apply.");
        }
        ui::dim(ui, "WAV, MP3, WMA, M4A, OGG or FLAC, up to 5 MB. A copy is kept in Tempo's sounds folder.");
        if ui.small_button("Open sounds folder").clicked() {
            open_folder(&sound::sounds_dir());
            picker.refresh();
        }
    });
    ui.checkbox(&mut s.dark_mode, "Dark mode");
    ui.checkbox(&mut s.use_24h, "24-hour clock");
    });

    ui::card(ui, "Storage", |ui| {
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

    });

    ui::card(ui, "Keyboard shortcuts", |ui| {
    egui::Grid::new("shortcuts").num_columns(2).spacing([20.0, 6.0]).show(ui, |ui| {
        for (keys, what) in [
            ("Ctrl + 1 to 6", "Switch between the screens in the sidebar"),
            ("Space", "Start or pause the Pomodoro or stopwatch (when not typing)"),
            ("L", "Take a lap on the stopwatch"),
            ("V", "Turn the sound ripples on or off"),
        ] {
            ui.label(egui::RichText::new(keys).monospace());
            ui::dim(ui, what);
            ui.end_row();
        }
    });
    });

    about_card(ui, s, updater);
}

/// Version, release notes and update checks.
fn about_card(ui: &mut egui::Ui, s: &mut Settings, updater: &mut Updater) {
    ui::card(ui, "About", |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("Tempo {}", update::VERSION)).strong());
            if ui.small_button("Release notes").on_hover_text("Opens the releases page in your browser").clicked() {
                update::open_in_browser(&update::releases_page());
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let busy = updater.checking();
            if ui.add_enabled(!busy, egui::Button::new("Check for updates")).clicked() {
                updater.check(ui.ctx());
            }
            match &updater.state {
                update::State::Idle => {}
                update::State::Checking => {
                    ui.spinner();
                    ui::dim(ui, "Checking…");
                }
                update::State::UpToDate => {
                    ui.label(egui::RichText::new("You're up to date.").color(ui::BREAK));
                }
                update::State::Available { version, url } => {
                    ui.label(egui::RichText::new(format!("Version {version} is available.")).color(ui::ACCENT));
                    if ui.button("Open download page").clicked() {
                        update::open_in_browser(url);
                    }
                }
                update::State::Failed(e) => {
                    ui.label(egui::RichText::new(e).color(ui::WARNING));
                }
            }
        });
        ui.add_space(4.0);
        ui.checkbox(&mut s.update_check, "Also check automatically, about once a week");
        ui::dim(
            ui,
            "Tempo works fully offline. It only contacts GitHub when you check (or weekly, if you tick the box), and never downloads or installs anything by itself.",
        );
    });
}

fn ripples_ui(
    ui: &mut egui::Ui,
    s: &mut Settings,
    visual: &Visualizer,
    status: Status,
    picker: &mut AppPicker,
) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Sound ripples").size(22.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui::switch(ui, &mut s.visualizer);
        });
    });

    // Live preview.
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    ui.painter().rect_filled(rect, 14.0, ui.visuals().extreme_bg_color);
    let style = Style {
        color: s.vis_color,
        look: s.vis_look,
        dark: s.dark_mode,
        strength: s.vis_strength as f32 / 100.0,
    };
    visual.paint(ui.painter(), rect, style, None);
    let message = match &status {
        Status::Off => Some("Switch the ripples on to see them here".to_string()),
        Status::NoApps => Some("Tick an app below".to_string()),
        Status::Quiet => Some("Play some music".to_string()),
        Status::Unavailable(e) => Some(e.clone()),
        Status::Hearing(_) => None,
    };
    if let Some(m) = message {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            m,
            egui::FontId::proportional(14.0),
            ui.visuals().weak_text_color(),
        );
    } else if let Status::Hearing(Some(exe)) = &status {
        ui.painter().text(
            rect.left_top() + vec2(12.0, 10.0),
            egui::Align2::LEFT_TOP,
            format!("Following {}", apps::friendly_name(exe)),
            egui::FontId::proportional(13.0),
            ui.visuals().text_color(),
        );
    }
    ui.add_space(4.0);

    ui::card(ui, "Listen to", |ui| {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut s.vis_only_apps, false, "All sound");
            ui.selectable_value(&mut s.vis_only_apps, true, "Only my apps");
        });
        if !s.vis_only_apps {
            ui::dim(ui, "Reacts to everything this PC plays.");
            return;
        }
        ui::dim(ui, "Tick the apps to react to. If two are playing, the one that started last wins.");
        let list = apps::picker_list(&picker.found, &s.vis_apps);
        if list.is_empty() {
            ui::dim(ui, "No apps found yet. Open your music app and play something.");
        }
        for app in &list {
            ui.horizontal(|ui| {
                let mut ticked = s.vis_apps.contains(&app.exe);
                if ui.checkbox(&mut ticked, &app.name).on_hover_text(&app.exe).changed() {
                    if ticked {
                        s.vis_apps.push(app.exe.clone());
                    } else {
                        s.vis_apps.retain(|e| e != &app.exe);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if app.playing {
                        ui.label(egui::RichText::new("playing").small().color(ui::BREAK));
                    } else {
                        let state = if app.running { "open" } else { "not open" };
                        ui.label(egui::RichText::new(state).small().weak());
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut picker.typed)
                    .hint_text("Not listed? Type its .exe name")
                    .desired_width(240.0),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("Add").clicked() || entered {
                if let Some(exe) = apps::normalise_exe(&picker.typed) {
                    if !s.vis_apps.contains(&exe) {
                        s.vis_apps.push(exe);
                    }
                    picker.typed.clear();
                }
            }
        });
        ui::dim(ui, "A browser counts as one app, so all its tabs are heard. For YouTube Music on its own, use its desktop app or ytm-rs.");
        if let Some(problem) = visual.problem() {
            ui.label(egui::RichText::new(problem).color(ui::WARNING));
        }
    });

    ui::card(ui, "Look", |ui| {
        egui::Grid::new("ripple_look").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
            ui.label("Style");
            ui.horizontal(|ui| {
                for look in Look::ALL {
                    ui.selectable_value(&mut s.vis_look, look, look.name());
                }
            });
            ui.end_row();

            ui.label("Colour");
            ui.horizontal(|ui| {
                for (i, (name, low, high)) in visualizer::COLORS.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    let rgb = |c: &[u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
                    let p = ui.painter();
                    p.circle_filled(r.center(), 10.0, rgb(low));
                    p.circle_filled(r.center() + vec2(3.0, -3.0), 5.0, rgb(high));
                    if s.vis_color == i {
                        p.circle_stroke(r.center(), 13.0, egui::Stroke::new(2.0, ui.visuals().strong_text_color()));
                    }
                    if resp.on_hover_text(*name).clicked() {
                        s.vis_color = i;
                    }
                }
            });
            ui.end_row();

            ui.label("Strength");
            ui.add(egui::Slider::new(&mut s.vis_strength, 10..=100).suffix("%"));
            ui.end_row();
        });
    });

    ui::dim(ui, "Only listens while switched on. Nothing is recorded; each moment of sound is reduced to a few numbers and discarded.");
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
