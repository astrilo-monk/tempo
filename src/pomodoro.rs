use crate::app::Env;
use crate::db::{Db, NewSession};
use crate::review::target_line;
use crate::routine::{Action, Editor, Routine, Step};
use crate::session::Outcome;
use crate::settings::Settings;
use crate::ui;
use crate::util::{fmt_countdown, until_next_second};
use chrono::{Local, NaiveDate, TimeZone, Utc};
use eframe::egui::{self, Ui};
use std::time::{Duration, Instant};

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
            ended_at: Utc::now().timestamp(),
            duration_secs: elapsed.as_secs() as i64,
            outcome,
            reason,
        })
    }

    /// Called when the app closes: keeps the focus time you already put in.
    pub fn on_exit(&self, db: &Db) {
        self.log(db, Outcome::Abandoned, "");
    }

    /// Gives up on the current phase and puts it back to the start.
    fn cancel(&mut self, env: &mut Env) {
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
        if self.running() {
            self.pause();
        } else if self.phase != Phase::Focus || !self.label.trim().is_empty() {
            self.start();
        }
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
        if let Some(d) = self.deadline {
            if Instant::now() >= d {
                self.finish(env, End::RanOut);
            }
        } else if self.untouched() && self.total != self.length(self.phase, env.settings) {
            // Picked up a changed duration from Settings.
            self.enter(self.phase, env.settings, false);
        }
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

        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(self.phase.name()).color(color).size(16.0));
        });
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
            if ui.button("Routines...").clicked() {
                self.manager = Some(Manager { editor: Editor::default(), saved: env.db.routines() });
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

    #[test]
    fn skipping_focus_does_not_count() {
        let (p, c) = next_phase(Phase::Focus, 2, 4, false);
        assert_eq!((p, c), (Phase::Short, 2));
    }
}
