use crate::app::Env;
use crate::db::{Db, NewSession};
use crate::glance::{Glance, Tool};
use crate::recovery::{HEARTBEAT, Snapshot, away_text, slept};
use crate::review::target_line;
use crate::routine::{Action, Editor, Routine, Step};
use crate::session::Outcome;
use crate::settings::Settings;
use crate::stats::clock_time;
use crate::ui;
use crate::util::{fmt_countdown, fmt_total, until_next_second};
use chrono::{Local, NaiveDate, TimeZone, Utc};
use eframe::egui::{self, Ui};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Focus,
    Short,
    Long,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Focus => "Focus",
            Phase::Short => "Short break",
            Phase::Long => "Long break",
        }
    }
}

/// Decides what comes after a phase. Returns the next phase and the updated
/// count of completed focus sessions in the current cycle.
pub fn next_phase(phase: Phase, cycle: u32, before_long: u32, focus_done: bool) -> (Phase, u32) {
    match phase {
        Phase::Focus => {
            let cycle = if focus_done { cycle + 1 } else { cycle };
            if cycle >= before_long {
                (Phase::Long, cycle)
            } else {
                (Phase::Short, cycle)
            }
        }
        Phase::Short => (Phase::Focus, cycle),
        Phase::Long => (Phase::Focus, 0),
    }
}

/// Focus time needed before ending a session early still counts as a session.
const MIN_COUNTED: Duration = Duration::from_secs(60);

/// A focus session counts toward the cycle if it ran to the end, or if you
/// stopped it after at least a minute of work.
pub fn counts_as_session(phase: Phase, completed: bool, elapsed: Duration) -> bool {
    phase == Phase::Focus && (completed || elapsed >= MIN_COUNTED)
}

fn phase_len(phase: Phase, s: &Settings) -> Duration {
    let mins = match phase {
        Phase::Focus => s.focus_min,
        Phase::Short => s.short_min,
        Phase::Long => s.long_min,
    };
    Duration::from_secs(mins as u64 * 60)
}

/// How the current phase is being left.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// The countdown reached zero.
    RanOut,
    /// Finish was pressed: the work is done.
    Finished,
    /// Skipped before starting, or a break cut short.
    Skipped,
}

/// A routine in progress. It is a copy, so editing the saved one changes
/// nothing until the next run.
#[derive(Clone)]
struct Run {
    name: String,
    steps: Vec<Step>,
    at: usize,
}

/// The Routines window and the saved routines it shows.
struct Manager {
    editor: Editor,
    saved: Vec<Routine>,
}

/// A session waiting for you to decide what happened to it.
struct Recovery {
    snap: Snapshot,
    /// Set if you correct the focused time.
    minutes: Option<u32>,
    /// The computer slept while Tempo was open, as opposed to Tempo closing.
    slept: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Resume,
    Complete,
    Unfinished,
    Discard,
}

/// The "I was interrupted" box.
struct Interrupt {
    reason: String,
    was_running: bool,
    fresh: bool,
}

/// Duration presets: (name, focus, short break, long break) in minutes.
const PRESETS: [(&str, u32, u32, u32); 3] = [
    ("Classic 25/5", 25, 5, 15),
    ("Deep work 50/10", 50, 10, 30),
    ("Marathon 90/15", 90, 15, 30),
];

pub struct Pomodoro {
    phase: Phase,
    cycle: u32,
    label: String,
    total: Duration,
    paused_left: Duration,
    deadline: Option<Instant>,
    started_unix: i64,
    recent: Vec<String>,
    recent_dirty: bool,
    interrupting: Option<Interrupt>,
    /// A session that has just ended and could use a note.
    note_for: Option<i64>,
    /// Focus time already recorded today, read once until something changes.
    today: Option<(NaiveDate, i64)>,
    run: Option<Run>,
    manager: Option<Manager>,
    recovery: Option<Recovery>,
    /// This window looks after the saved copy of the open session.
    keeper: bool,
    saved: Option<(Snapshot, Instant)>,
    /// Last time the running countdown was looked at, and how far it was.
    seen: Option<(Instant, SystemTime, Duration)>,
    /// When a recovered session really ended.
    ended_at: Option<i64>,
}

impl Pomodoro {
    pub fn new(s: &Settings) -> Self {
        let total = phase_len(Phase::Focus, s);
        Self {
            phase: Phase::Focus,
            cycle: 0,
            label: String::new(),
            total,
            paused_left: total,
            deadline: None,
            started_unix: 0,
            recent: Vec::new(),
            recent_dirty: true,
            interrupting: None,
            note_for: None,
            today: None,
            run: None,
            manager: None,
            recovery: None,
            keeper: false,
            saved: None,
            seen: None,
            ended_at: None,
        }
    }

    pub fn running(&self) -> bool {
        self.deadline.is_some()
    }

    /// The session waiting for a note, if one has just ended.
    pub fn take_note_request(&mut self) -> Option<i64> {
        self.note_for.take()
    }

    /// History may have changed: read today's total again.
    pub fn refresh_today(&mut self) {
        self.today = None;
    }

    /// Focus time today, counting the session in progress.
    fn focus_today(&mut self, db: &Db) -> i64 {
        let day = Local::now().date_naive();
        let recorded = match self.today {
            Some((d, secs)) if d == day => secs,
            _ => {
                let midnight = day
                    .and_hms_opt(0, 0, 0)
                    .and_then(|t| Local.from_local_datetime(&t).earliest())
                    .map(|t| t.timestamp())
                    .unwrap_or(0);
                let secs = db.focus_secs_since(midnight);
                self.today = Some((day, secs));
                secs
            }
        };
        let live = if self.phase == Phase::Focus { self.elapsed().as_secs() as i64 } else { 0 };
        recorded + live
    }

    /// The routine step being run, if a routine is on.
    fn step(&self) -> Option<Step> {
        self.run.as_ref().and_then(|r| r.steps.get(r.at).copied())
    }

    fn length(&self, phase: Phase, s: &Settings) -> Duration {
        match self.step() {
            Some(step) => Duration::from_secs(step.minutes as u64 * 60),
            None => phase_len(phase, s),
        }
    }

    fn start_routine(&mut self, r: &Routine, s: &Settings) {
        let steps = r.expanded();
        let Some(first) = steps.first().copied() else { return };
        self.run = Some(Run { name: r.name.clone(), steps, at: 0 });
        self.enter(phase_of(first), s, false);
    }

    fn end_routine(&mut self, s: &Settings) {
        self.run = None;
        self.enter(Phase::Focus, s, false);
    }

    fn remaining(&self) -> Duration {
        match self.deadline {
            Some(d) => d.saturating_duration_since(Instant::now()),
            None => self.paused_left,
        }
    }

    fn elapsed(&self) -> Duration {
        self.total.saturating_sub(self.remaining())
    }

    fn untouched(&self) -> bool {
        self.deadline.is_none() && self.paused_left == self.total
    }

    fn start(&mut self) {
        if self.deadline.is_none() {
            if self.untouched() {
                self.started_unix = Utc::now().timestamp();
            }
            self.deadline = Some(Instant::now() + self.paused_left);
        }
    }

    fn pause(&mut self) {
        if let Some(d) = self.deadline.take() {
            self.paused_left = d.saturating_duration_since(Instant::now());
        }
    }

    fn enter(&mut self, phase: Phase, s: &Settings, run: bool) {
        self.phase = phase;
        self.total = self.length(phase, s);
        self.paused_left = self.total;
        self.deadline = None;
        if run {
            self.start();
        }
    }

    /// Writes the current focus session to history. Very short runs are left
    /// out, except interruptions, which are worth knowing about.
    fn log(&self, db: &Db, outcome: Outcome, reason: &str) -> Option<i64> {
        let elapsed = self.elapsed();
        let least = match outcome {
            Outcome::Interrupted => Duration::from_secs(1),
            _ => MIN_COUNTED,
        };
        if self.phase != Phase::Focus || (elapsed < least && elapsed < self.total) {
            return None;
        }
        db.record(&NewSession {
            kind: "pomodoro",
            label: &self.label,
            started_at: self.started_unix,
            ended_at: self.ended_at.unwrap_or_else(|| Utc::now().timestamp()),
            duration_secs: elapsed.as_secs() as i64,
            outcome,
            reason,
        })
    }

    /// Called when the app closes. The open session is saved so you can decide
    /// about it next time. If it can't be saved, the time is logged instead.
    pub fn on_exit(&mut self, db: &Db) {
        if !self.keeper {
            self.log(db, Outcome::Abandoned, "");
        } else if self.recovery.is_none() {
            self.pause();
            self.saved = None;
            self.persist(db);
        }
    }

    /// Called once at start-up by the window that keeps the saved session.
    pub fn open_saved(&mut self, db: &Db) {
        self.keeper = true;
        let Some(snap) = db.load_active() else { return };
        // Under a minute on a single session isn't worth asking about.
        if snap.routine.is_empty() && snap.elapsed_secs < MIN_COUNTED.as_secs() as i64 {
            db.clear_active();
        } else {
            self.recovery = Some(Recovery { snap, minutes: None, slept: false });
        }
    }

    /// Whether there is something that would be worth recovering.
    fn tracked(&self) -> bool {
        self.run.is_some() || (self.phase == Phase::Focus && !self.untouched())
    }

    fn snapshot(&self) -> Snapshot {
        let run = self.run.as_ref();
        Snapshot {
            phase: match self.phase {
                Phase::Focus => "focus",
                Phase::Short => "short",
                Phase::Long => "long",
            }
            .into(),
            label: self.label.clone(),
            started_unix: self.started_unix,
            total_secs: self.total.as_secs() as i64,
            elapsed_secs: self.elapsed().as_secs() as i64,
            running: self.running(),
            seen_unix: Utc::now().timestamp(),
            cycle: self.cycle,
            routine: run.map(|r| r.name.clone()).unwrap_or_default(),
            steps: run.map(|r| Routine::encode_steps(&r.steps)).unwrap_or_default(),
            at: run.map(|r| r.at).unwrap_or(0),
        }
    }

    /// Writes the saved copy when the session changes, and every so often while
    /// it runs.
    fn persist(&mut self, db: &Db) {
        if !self.keeper || self.recovery.is_some() {
            return;
        }
        if !self.tracked() {
            if self.saved.take().is_some() {
                db.clear_active();
            }
            return;
        }
        let now = self.snapshot();
        let due = self.saved.as_ref().is_none_or(|(old, at)| {
            now.changed_from(old) || (now.running && at.elapsed() >= HEARTBEAT)
        });
        if due {
            db.save_active(&now);
            self.saved = Some((now, Instant::now()));
        }
    }

    /// Stops the countdown and asks, if the computer slept since the last look.
    fn check_for_sleep(&mut self) {
        if !self.running() || !self.tracked() {
            self.seen = None;
            return;
        }
        let wall = SystemTime::now();
        if let Some((steady, then, elapsed)) = self.seen {
            if slept(steady.elapsed(), wall.duration_since(then).unwrap_or_default()) {
                // Go back to what had passed before the gap.
                self.deadline = None;
                self.paused_left = self.total.saturating_sub(elapsed);
                let mut snap = self.snapshot();
                snap.seen_unix = then
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(snap.seen_unix);
                self.seen = None;
                self.interrupting = None;
                self.recovery = Some(Recovery { snap, minutes: None, slept: true });
                return;
            }
        }
        self.seen = Some((Instant::now(), wall, self.elapsed()));
    }

    /// Puts the saved session back, paused, with `focused` seconds counted.
    fn restore(&mut self, snap: &Snapshot, focused: i64) {
        self.phase = match snap.phase.as_str() {
            "short" => Phase::Short,
            "long" => Phase::Long,
            _ => Phase::Focus,
        };
        self.label = snap.label.clone();
        self.started_unix = snap.started_unix;
        self.total = Duration::from_secs(snap.total_secs.max(0) as u64);
        self.paused_left = self.total.saturating_sub(Duration::from_secs(focused.max(0) as u64));
        self.deadline = None;
        self.cycle = snap.cycle;
        let steps = Routine::decode_steps(&snap.steps);
        self.run = (snap.at < steps.len())
            .then(|| Run { name: snap.routine.clone(), steps, at: snap.at });
    }

    fn recover(&mut self, choice: Choice, env: &mut Env) {
        let Some(r) = self.recovery.take() else { return };
        let focused = r.minutes.map_or(r.snap.elapsed_secs, |m| m as i64 * 60);
        self.restore(&r.snap, focused);
        match choice {
            // A step never started stays that way until you press Start.
            Choice::Resume if r.snap.unstarted() => {}
            Choice::Resume => self.start(),
            Choice::Complete => {
                // Recorded as ending when it was last seen, and the next phase waits.
                self.ended_at = Some(r.snap.seen_unix);
                let settings = Settings { auto_advance: false, ..env.settings.clone() };
                let mut quiet = Env { db: env.db, settings: &settings, notices: env.notices };
                self.finish(&mut quiet, End::Finished);
                self.ended_at = None;
            }
            Choice::Unfinished => {
                self.ended_at = Some(r.snap.seen_unix);
                self.log(env.db, Outcome::Abandoned, "");
                self.ended_at = None;
                self.reset(env.settings);
            }
            Choice::Discard => {
                self.run = None;
                self.recent_dirty = true;
                self.enter(Phase::Focus, env.settings, false);
            }
        }
        self.today = None;
        // Force the saved copy to match, or go.
        self.saved = None;
        if self.keeper {
            env.db.clear_active();
        }
        self.persist(env.db);
    }

    /// The choice about a recovered session. Drawn on whichever screen is open,
    /// and it stays until answered.
    pub fn recovery_box(&mut self, ctx: &egui::Context, env: &mut Env) {
        let Some(r) = self.recovery.as_mut() else { return };
        let mut choice = None;
        if r.snap.unstarted() {
            // A routine waiting at a step that was never started.
            egui::Modal::new(egui::Id::unique("recovery")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(egui::RichText::new("Continue your routine?").size(18.0));
                let steps = Routine::decode_steps(&r.snap.steps).len();
                ui.label(format!("{}: step {} of {steps} is next.", r.snap.routine, r.snap.at + 1));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let size = egui::vec2(90.0, 30.0);
                    if ui::primary_button(ui, true, "Continue", ui::ACCENT, size).clicked() {
                        choice = Some(Choice::Resume);
                    }
                    if ui.button("End routine").clicked() {
                        choice = Some(Choice::Discard);
                    }
                });
            });
            if let Some(c) = choice {
                self.recover(c, env);
            }
            return;
        }
        egui::Modal::new(egui::Id::unique("recovery")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(egui::RichText::new("You have an unfinished session").size(18.0));
            let focus = r.snap.phase == "focus";
            let task = if !focus {
                format!("Break in routine \"{}\"", r.snap.routine)
            } else if r.snap.label.trim().is_empty() {
                "Focus".to_string()
            } else {
                r.snap.label.trim().to_string()
            };
            ui.label(egui::RichText::new(task).strong());
            ui.label(format!(
                "{} of {} done, started {}.",
                fmt_total(r.snap.elapsed_secs),
                fmt_total(r.snap.total_secs),
                clock_time(r.snap.started_unix, "%a %H:%M")
            ));
            ui::dim(ui, if r.slept {
                "Your computer slept, or its clock changed, while the timer was running. That time hasn't been counted."
            } else {
                "Tempo closed while this was open. Time since then hasn't been counted."
            });
            ui::dim(ui, &format!(
                "Last seen {}. {}",
                clock_time(r.snap.seen_unix, "%a %H:%M"),
                away_text(Utc::now().timestamp(), r.snap.seen_unix)
            ));
            let most = (r.snap.total_secs / 60).max(0) as u32;
            let mut minutes = r.minutes.unwrap_or((r.snap.elapsed_secs / 60) as u32);
            if focus {
                ui.horizontal(|ui| {
                    ui.label("Time you really focused");
                    if ui.add(egui::DragValue::new(&mut minutes).range(0..=most).suffix(" min")).changed() {
                        r.minutes = Some(minutes);
                    }
                });
            }
            let focused = r.minutes.map_or(r.snap.elapsed_secs, |m| m as i64 * 60);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let size = egui::vec2(80.0, 30.0);
                if ui::primary_button(ui, focused < r.snap.total_secs, "Resume", ui::ACCENT, size).clicked() {
                    choice = Some(Choice::Resume);
                }
                if focus {
                    let enough = focused >= MIN_COUNTED.as_secs() as i64;
                    if ui.add_enabled(enough, egui::Button::new("Save as completed")).clicked() {
                        choice = Some(Choice::Complete);
                    }
                    if ui.add_enabled(enough, egui::Button::new("Save as unfinished")).clicked() {
                        choice = Some(Choice::Unfinished);
                    }
                }
                if ui.button("Discard").clicked() {
                    choice = Some(Choice::Discard);
                }
            });
        });
        if let Some(c) = choice {
            self.recover(c, env);
        }
    }

    /// Gives up on the current phase and puts it back to the start. Focus time
    /// already put in is saved as a cancelled session.
    pub fn cancel(&mut self, env: &mut Env) {
        self.log(env.db, Outcome::Cancelled, "");
        self.reset(env.settings);
    }

    fn reset(&mut self, s: &Settings) {
        self.recent_dirty = true;
        self.today = None;
        self.interrupting = None;
        self.enter(self.phase, s, false);
    }

    fn interrupt(&mut self, env: &mut Env, reason: &str) {
        self.note_for = self.log(env.db, Outcome::Interrupted, reason);
        self.reset(env.settings);
    }

    /// Start or pause (the keyboard shortcut). Won't start a focus session
    /// without a task, same as the button.
    pub fn toggle(&mut self) {
        if self.interrupting.is_some() || self.recovery.is_some() {
            return;
        }
        if self.running() {
            self.pause();
        } else if self.phase != Phase::Focus || !self.label.trim().is_empty() {
            self.start();
        }
    }

    /// What the tray and mini timer show, while a phase is running or paused
    /// part-way.
    pub fn glance(&self) -> Option<Glance> {
        if !self.running() && self.untouched() {
            return None;
        }
        let frac = if self.total.is_zero() {
            0.0
        } else {
            (self.elapsed().as_secs_f32() / self.total.as_secs_f32()).clamp(0.0, 1.0)
        };
        let color = match self.phase {
            Phase::Focus => ui::ACCENT,
            Phase::Short => ui::BREAK,
            Phase::Long => ui::LONG_BREAK,
        };
        Some(Glance {
            tool: Tool::Pomodoro,
            what: self.phase.name().to_string(),
            label: if self.phase == Phase::Focus { self.label.trim().to_string() } else { String::new() },
            time: fmt_countdown(self.remaining()),
            running: self.running(),
            frac,
            color,
        })
    }

    /// When the display next needs to change, if a countdown is running.
    pub fn next_wake(&self) -> Option<Duration> {
        self.deadline.map(|_| until_next_second(self.remaining()))
    }

    /// Text for the window title while a phase is running.
    pub fn title_text(&self) -> Option<String> {
        self.deadline?;
        let what = if self.phase == Phase::Focus && !self.label.trim().is_empty() {
            format!("{} - {}", self.phase.name(), self.label.trim())
        } else {
            self.phase.name().to_string()
        };
        Some(format!("{} · {}", fmt_countdown(self.remaining()), what))
    }

    fn finish(&mut self, env: &mut Env, how: End) {
        let s = env.settings;
        let was = self.phase;
        let done = how != End::Skipped;
        if done {
            self.note_for = self.log(env.db, Outcome::Completed, "");
        }
        self.recent_dirty = true;
        self.today = None;
        self.interrupting = None;
        let counted = done && counts_as_session(was, how == End::RanOut, self.elapsed());
        let auto = done && s.auto_advance;
        if let Some(run) = self.run.as_mut() {
            run.at += 1;
            let name = run.name.clone();
            match self.step() {
                Some(step) => self.enter(phase_of(step), s, auto),
                None => {
                    self.end_routine(s);
                    env.notices.push(format!("Routine \"{name}\" finished."));
                    return;
                }
            }
        } else {
            let (next, cycle) = next_phase(was, self.cycle, s.sessions_before_long, counted);
            self.cycle = cycle;
            self.enter(next, s, auto);
        }
        if how == End::RanOut {
            env.notices.push(match was {
                Phase::Focus => format!("Focus session done. Up next: {}.", self.phase.name().to_lowercase()),
                _ => "Break over. Ready to focus.".to_string(),
            });
        }
    }

    pub fn tick(&mut self, env: &mut Env) {
        if self.recovery.is_some() {
            return;
        }
        // Before the deadline check: time asleep must not finish a session.
        self.check_for_sleep();
        if self.recovery.is_some() {
            return;
        }
        if let Some(d) = self.deadline {
            if Instant::now() >= d {
                self.finish(env, End::RanOut);
            }
        } else if self.untouched() && self.total != self.length(self.phase, env.settings) {
            // Picked up a changed duration from Settings.
            self.enter(self.phase, env.settings, false);
        }
        self.persist(env.db);
    }

    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env, s: &mut Settings) {
        if self.recent_dirty {
            self.recent = env.db.recent_labels("pomodoro", 5);
            self.recent_dirty = false;
        }
        let color = match self.phase {
            Phase::Focus => ui::ACCENT,
            Phase::Short => ui::BREAK,
            Phase::Long => ui::LONG_BREAK,
        };
        let session_started = self.phase == Phase::Focus && !self.untouched();
        let needs_task = self.phase == Phase::Focus && self.label.trim().is_empty();

        // Top right, where it can be seen without scrolling.
        let corner = egui::Rect::from_min_size(
            ui.max_rect().right_top() + egui::vec2(-100.0, 4.0),
            egui::vec2(92.0, 26.0),
        );
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(self.phase.name()).color(color).size(16.0));
        });
        if ui.put(corner, egui::Button::new("Routines...")).clicked() {
            self.manager = Some(Manager { editor: Editor::default(), saved: env.db.routines() });
        }
        ui.add_space(4.0);

        // 1. What are you working on?
        ui::centered_block(ui, 340.0, |ui| {
            ui.add_sized(
                [340.0, 30.0],
                egui::TextEdit::singleline(&mut self.label)
                    .hint_text("What are you working on? e.g. Compiler Design")
                    .char_limit(60),
            );
            if !self.recent.is_empty() && !session_started {
                ui.horizontal_wrapped(|ui| {
                    ui::dim(ui, "Recent:");
                    for name in self.recent.clone() {
                        let shown: String = if name.chars().count() > 18 {
                            format!("{}...", name.chars().take(17).collect::<String>())
                        } else {
                            name.clone()
                        };
                        if ui.small_button(shown).on_hover_text(&name).clicked() {
                            self.label = name;
                        }
                    }
                });
            }
        });
        ui.add_space(6.0);

        // 2. The ring
        let frac = if self.total.is_zero() {
            0.0
        } else {
            self.elapsed().as_secs_f32() / self.total.as_secs_f32()
        };
        ui::ring(ui, 230.0, frac, color, &fmt_countdown(self.remaining()), "remaining");
        ui.add_space(6.0);

        // 3. Session dots and caption
        let total = match &self.run {
            Some(_) => 0,
            None => s.sessions_before_long,
        };
        let states: Vec<ui::Dot> = (0..total)
            .map(|i| {
                if i < self.cycle {
                    ui::Dot::Done
                } else if i == self.cycle && self.phase == Phase::Focus {
                    ui::Dot::Active { progress: frac }
                } else {
                    ui::Dot::Todo
                }
            })
            .collect();
        ui::dots(ui, &states, color);
        ui.vertical_centered(|ui| {
            let caption = if let Some(run) = &self.run {
                format!("{}: step {} of {}", run.name, run.at + 1, run.steps.len())
            } else if self.phase == Phase::Focus {
                format!("Session {} of {}", (self.cycle + 1).min(total), total)
            } else {
                format!("{} of {} focus sessions done", self.cycle.min(total), total)
            };
            ui::dim(ui, &caption);
            let done = self.focus_today(env.db);
            if let Some((text, _)) = target_line(done, s.focus_target_min) {
                ui::dim(ui, &format!("Today: {text}"));
            }
        });
        ui.add_space(6.0);

        // 4. Controls
        if session_started {
            let w = ui::row_width(ui, 4, 90.0);
            ui::centered_block(ui, w, |ui| {
                ui.horizontal(|ui| {
                    let main = if self.running() { "Pause" } else { "Resume" };
                    if ui::primary_button(ui, true, main, color, egui::vec2(90.0, 32.0)).clicked() {
                        if self.running() {
                            self.pause();
                        } else {
                            self.start();
                        }
                    }
                    let size = [90.0, 32.0];
                    if ui
                        .add_sized(size, egui::Button::new("Finish"))
                        .on_hover_text("The work is done: save it as completed")
                        .clicked()
                    {
                        self.finish(env, End::Finished);
                    }
                    if ui
                        .add_sized(size, egui::Button::new("Interrupted"))
                        .on_hover_text("Something pulled you away")
                        .clicked()
                    {
                        self.interrupting = Some(Interrupt {
                            reason: String::new(),
                            was_running: self.running(),
                            fresh: true,
                        });
                        self.pause();
                    }
                    if ui
                        .add_sized(size, egui::Button::new("Cancel"))
                        .on_hover_text("Give up on this session")
                        .clicked()
                    {
                        self.cancel(env);
                    }
                });
            });
        } else {
            let controls_w = ui::row_width(ui, 3, 90.0);
            ui::centered_block(ui, controls_w, |ui| {
                ui.horizontal(|ui| {
                    let main = if self.running() { "Pause" } else { "Start" };
                    let can_press = self.running() || !needs_task;
                    if ui::primary_button(ui, can_press, main, color, egui::vec2(90.0, 32.0)).clicked() {
                        if self.running() {
                            self.pause();
                        } else {
                            self.start();
                        }
                    }
                    if ui.add_sized([90.0, 32.0], egui::Button::new("Skip")).clicked() {
                        self.finish(env, End::Skipped);
                    }
                    if ui.add_sized([90.0, 32.0], egui::Button::new("Reset")).clicked() {
                        self.reset(env.settings);
                    }
                });
            });
        }
        self.interrupt_box(ui, env);
        self.routines_window(ui, env);
        // A press just now is saved straight away, not at the next look.
        self.persist(env.db);
        if needs_task && !self.running() {
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Write what you're working on to start the timer.")
                        .color(ui::WARNING),
                );
            });
        }

        // 5. Durations
        ui.add_space(10.0);
        ui.separator();
        if let Some(run) = &self.run {
            let next = run.steps.get(run.at + 1).map(|st| {
                format!("Next: {} min {}", st.minutes, if st.focus { "focus" } else { "break" })
            });
            ui.vertical_centered(|ui| {
                ui::dim(ui, next.as_deref().unwrap_or("This is the last step."));
                if ui.button("End routine").clicked() {
                    self.log(env.db, Outcome::Cancelled, "");
                    self.recent_dirty = true;
                    self.today = None;
                    self.end_routine(env.settings);
                }
            });
            return;
        }
        ui.vertical_centered(|ui| ui::dim(ui, "Durations"));
        let spacing = ui.spacing().item_spacing.x;
        let cells_w = 3.0 * 110.0 + 2.0 * spacing;
        ui::centered_block(ui, cells_w, |ui| {
            ui.horizontal(|ui| {
                let layout = egui::Layout::top_down(egui::Align::Center);
                let size = egui::vec2(110.0, 52.0);
                for (name, value, max) in [
                    ("Focus", &mut s.focus_min, 240u32),
                    ("Short break", &mut s.short_min, 60),
                    ("Long break", &mut s.long_min, 120),
                ] {
                    ui::cell(ui, size, layout, |ui| {
                        ui::dim(ui, name);
                        ui.add(egui::DragValue::new(value).range(1..=max).suffix(" min"));
                    });
                }
            });
        });
        let presets_w = ui::row_width(ui, PRESETS.len(), 120.0);
        ui::centered_block(ui, presets_w, |ui| {
            ui.horizontal(|ui| {
                for (name, f, sb, lb) in PRESETS {
                    if ui.add_sized([120.0, 26.0], egui::Button::new(name)).clicked() {
                        s.focus_min = f;
                        s.short_min = sb;
                        s.long_min = lb;
                    }
                }
            });
        });
        ui.vertical_centered(|ui| {
            if self.running() || session_started {
                ui::dim(ui, "Changes apply from the next phase.");
            }
        });
    }
}

fn phase_of(step: Step) -> Phase {
    if step.focus { Phase::Focus } else { Phase::Short }
}

impl Pomodoro {
    fn routines_window(&mut self, ui: &mut Ui, env: &mut Env) {
        let can_start = self.untouched() || (self.phase != Phase::Focus && !self.running());
        let Some(m) = self.manager.as_mut() else { return };
        let ctx = ui.ctx().clone();
        match m.editor.show(&ctx, &m.saved, can_start) {
            Some(Action::Save(r)) => {
                env.db.save_routine(&r);
                m.saved = env.db.routines();
            }
            Some(Action::Delete(id)) => {
                env.db.delete_routine(id);
                m.saved = env.db.routines();
            }
            Some(Action::Start(r)) => {
                self.manager = None;
                self.start_routine(&r, env.settings);
            }
            Some(Action::Close) => self.manager = None,
            None => {}
        }
    }

    fn interrupt_box(&mut self, ui: &mut Ui, env: &mut Env) {
        let Some(draft) = self.interrupting.as_mut() else { return };
        let ctx = ui.ctx().clone();
        let (mut save, mut back) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("interrupted")).show(&ctx, |ui| {
            ui.set_width(340.0);
            ui.label(egui::RichText::new("Session interrupted").size(18.0));
            ui.add_space(6.0);
            let field = ui.add(
                egui::TextEdit::singleline(&mut draft.reason)
                    .hint_text("What happened? (optional)")
                    .char_limit(80)
                    .desired_width(f32::INFINITY),
            );
            if draft.fresh {
                field.request_focus();
                draft.fresh = false;
            }
            save = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save |= ui::primary_button(ui, true, "Save", ui::ACCENT, egui::vec2(90.0, 30.0)).clicked();
                back = ui.button("Keep going").clicked();
            });
        });
        if save {
            let reason = draft.reason.clone();
            self.interrupt(env, &reason);
        } else if back || modal.should_close() {
            let resume = draft.was_running;
            self.interrupting = None;
            if resume {
                self.start();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glance_follows_the_session() {
        let s = Settings::default();
        let mut p = Pomodoro::new(&s);
        assert!(p.glance().is_none(), "untouched: nothing to show");
        p.label = "Maths".into();
        p.toggle();
        let g = p.glance().unwrap();
        assert!(g.running);
        assert_eq!((g.what.as_str(), g.label.as_str()), ("Focus", "Maths"));
        p.toggle();
        assert!(!p.glance().unwrap().running, "paused part-way still shows");
        let db = Db::open_memory().unwrap();
        let mut notices = Vec::new();
        p.cancel(&mut env(&db, &s, &mut notices));
        assert!(p.glance().is_none(), "cancel goes back to untouched");
    }

    #[test]
    fn cycle_to_long_break() {
        let (p, c) = next_phase(Phase::Focus, 0, 4, true);
        assert_eq!((p, c), (Phase::Short, 1));
        let (p, c) = next_phase(Phase::Focus, 3, 4, true);
        assert_eq!((p, c), (Phase::Long, 4));
        let (p, c) = next_phase(Phase::Long, 4, 4, true);
        assert_eq!((p, c), (Phase::Focus, 0));
    }

    #[test]
    fn ending_early_counts_after_a_minute() {
        let secs = Duration::from_secs;
        assert!(counts_as_session(Phase::Focus, true, secs(1500)));
        assert!(counts_as_session(Phase::Focus, false, secs(60)));
        assert!(!counts_as_session(Phase::Focus, false, secs(59)));
        assert!(!counts_as_session(Phase::Short, true, secs(300)));
    }

    fn started(minutes_done: u64) -> Pomodoro {
        let mut p = Pomodoro::new(&Settings::default());
        p.label = "Maths".into();
        p.paused_left = p.total - Duration::from_secs(minutes_done * 60);
        p
    }

    #[test]
    fn each_way_of_ending_is_recorded() {
        let db = Db::open_memory().unwrap();
        let settings = Settings::default();
        let mut notices = Vec::new();
        let mut env = Env { db: &db, settings: &settings, notices: &mut notices };
        started(10).finish(&mut env, End::Finished);
        started(5).cancel(&mut env);
        started(3).interrupt(&mut env, "door");
        started(2).on_exit(&db);
        let got: Vec<(Outcome, i64)> =
            db.sessions_since(0).iter().map(|s| (s.outcome, s.duration_secs)).collect();
        for want in [
            (Outcome::Completed, 600),
            (Outcome::Cancelled, 300),
            (Outcome::Interrupted, 180),
            (Outcome::Abandoned, 120),
        ] {
            assert!(got.contains(&want), "{want:?} missing from {got:?}");
        }
    }

    #[test]
    fn a_routine_runs_its_steps_in_order() {
        let db = Db::open_memory().unwrap();
        let settings = Settings::default();
        let mut notices = Vec::new();
        let mut env = Env { db: &db, settings: &settings, notices: &mut notices };
        let routine = Routine {
            id: 1,
            name: "Deep".into(),
            steps: vec![Step { focus: true, minutes: 50 }, Step { focus: false, minutes: 10 }],
            repeat: 2,
        };
        let mut p = Pomodoro::new(&settings);
        p.start_routine(&routine, &settings);
        for (phase, mins) in [(Phase::Focus, 50), (Phase::Short, 10), (Phase::Focus, 50), (Phase::Short, 10)] {
            assert_eq!((p.phase, p.total), (phase, Duration::from_secs(mins * 60)));
            p.finish(&mut env, End::Skipped);
        }
        assert!(p.run.is_none());
        assert_eq!(p.total, phase_len(Phase::Focus, &settings));
        assert_eq!(env.notices.len(), 1);
    }

    fn env<'a>(db: &'a Db, settings: &'a Settings, notices: &'a mut Vec<String>) -> Env<'a> {
        Env { db, settings, notices }
    }

    /// Runs a session, "crashes", and opens Tempo again.
    fn crashed_after(minutes: u64, db: &Db) -> Pomodoro {
        let mut p = started(minutes);
        p.keeper = true;
        p.start();
        p.persist(db);
        let mut again = Pomodoro::new(&Settings::default());
        again.open_saved(db);
        again
    }

    #[test]
    fn a_crashed_session_is_offered_and_waits() {
        let db = Db::open_memory().unwrap();
        let mut p = crashed_after(10, &db);
        assert!(p.recovery.is_some() && !p.running());
        p.toggle(); // the space bar must not start anything
        assert!(!p.running());
        assert!(db.sessions_since(0).is_empty());
        assert!(db.load_active().is_some(), "kept until you choose");
    }

    #[test]
    fn each_recovery_choice() {
        let settings = Settings::default();
        for choice in [Choice::Resume, Choice::Complete, Choice::Unfinished, Choice::Discard] {
            let db = Db::open_memory().unwrap();
            let mut notices = Vec::new();
            let mut p = crashed_after(10, &db);
            p.recover(choice, &mut env(&db, &settings, &mut notices));
            let logged = db.sessions_since(0);
            assert!(p.recovery.is_none());
            match choice {
                Choice::Resume => {
                    assert!(p.running() && logged.is_empty());
                    assert!(p.elapsed().as_secs().abs_diff(600) <= 1);
                    assert!(db.load_active().is_some());
                }
                Choice::Complete | Choice::Unfinished => {
                    let want = if choice == Choice::Complete { Outcome::Completed } else { Outcome::Abandoned };
                    assert_eq!((logged[0].outcome, logged[0].duration_secs), (want, 600));
                    assert!(!p.running() && db.load_active().is_none());
                }
                Choice::Discard => {
                    assert!(logged.is_empty() && !p.running() && db.load_active().is_none());
                }
            }
        }
    }

    #[test]
    fn the_focused_time_can_be_corrected() {
        let db = Db::open_memory().unwrap();
        let settings = Settings::default();
        let mut notices = Vec::new();
        let mut p = crashed_after(10, &db);
        p.recovery.as_mut().unwrap().minutes = Some(4);
        p.recover(Choice::Complete, &mut env(&db, &settings, &mut notices));
        assert_eq!(db.sessions_since(0)[0].duration_secs, 240);
    }

    #[test]
    fn an_unstarted_routine_step_is_not_started_for_you() {
        let db = Db::open_memory().unwrap();
        let settings = Settings::default();
        let mut notices = Vec::new();
        let routine = Routine { id: 1, name: "Deep".into(), steps: vec![Step { focus: true, minutes: 50 }], repeat: 2 };
        let mut p = Pomodoro::new(&settings);
        p.keeper = true;
        p.start_routine(&routine, &settings);
        // The second step, after the first was run.
        p.start();
        p.finish(&mut env(&db, &settings, &mut notices), End::Finished);
        p.pause();
        p.paused_left = p.total;
        p.persist(&db);
        let mut again = Pomodoro::new(&settings);
        again.open_saved(&db);
        again.recover(Choice::Resume, &mut env(&db, &settings, &mut notices));
        assert!(again.run.is_some() && !again.running() && again.untouched());
    }

    #[test]
    fn closing_keeps_the_session_for_next_time() {
        let db = Db::open_memory().unwrap();
        let mut p = started(10);
        p.keeper = true;
        p.start();
        p.on_exit(&db);
        assert!(db.sessions_since(0).is_empty());
        let saved = db.load_active().unwrap();
        assert!(!saved.running && saved.elapsed_secs.abs_diff(600) <= 1);
    }

    #[test]
    fn time_asleep_is_not_counted() {
        let db = Db::open_memory().unwrap();
        let settings = Settings::default();
        let mut notices = Vec::new();
        let mut p = started(10);
        p.start();
        // The last look was an hour ago, and by now the deadline has passed.
        p.seen = Some((Instant::now(), SystemTime::now() - Duration::from_secs(3600), Duration::from_secs(600)));
        p.deadline = Some(Instant::now());
        p.tick(&mut env(&db, &settings, &mut notices));
        assert!(p.recovery.is_some() && !p.running());
        assert_eq!(p.elapsed(), Duration::from_secs(600));
        assert!(db.sessions_since(0).is_empty() && notices.is_empty());
    }

    #[test]
    fn skipping_focus_does_not_count() {
        let (p, c) = next_phase(Phase::Focus, 2, 4, false);
        assert_eq!((p, c), (Phase::Short, 2));
    }
}
