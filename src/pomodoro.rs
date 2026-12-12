use crate::app::Env;
use crate::db::Db;
use crate::settings::Settings;
use crate::ui;
use crate::util::{fmt_countdown, until_next_second};
use chrono::Utc;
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
        }
    }

    pub fn running(&self) -> bool {
        self.deadline.is_some()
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
        self.total = phase_len(phase, s);
        self.paused_left = self.total;
        self.deadline = None;
        if run {
            self.start();
        }
    }

    /// Logs a focus session that did not finish, if it ran for a minute or more.
    fn log_partial(&self, db: &Db) {
        if self.phase == Phase::Focus && self.elapsed() >= MIN_COUNTED {
            db.log_session(
                "pomodoro",
                &self.label,
                self.started_unix,
                self.elapsed().as_secs() as i64,
                false,
            );
        }
    }

    /// Called when the app closes: keeps the focus time you already put in.
    pub fn on_exit(&self, db: &Db) {
        self.log_partial(db);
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

    fn finish(&mut self, env: &mut Env, completed: bool) {
        let s = env.settings;
        if self.phase == Phase::Focus {
            if completed {
                env.db.log_session(
                    "pomodoro",
                    &self.label,
                    self.started_unix,
                    self.total.as_secs() as i64,
                    true,
                );
            } else {
                self.log_partial(env.db);
            }
        }
        self.recent_dirty = true;
        let was = self.phase;
        let counted = counts_as_session(was, completed, self.elapsed());
        let (next, cycle) = next_phase(was, self.cycle, s.sessions_before_long, counted);
        self.cycle = cycle;
        let run = completed && s.auto_advance;
        self.enter(next, s, run);
        if completed {
            env.notices.push(match was {
                Phase::Focus => format!("Focus session done. Up next: {}.", next.name().to_lowercase()),
                _ => "Break over. Ready to focus.".to_string(),
            });
        }
    }

    pub fn tick(&mut self, env: &mut Env) {
        if let Some(d) = self.deadline {
            if Instant::now() >= d {
                self.finish(env, true);
            }
        } else if self.untouched() && self.total != phase_len(self.phase, env.settings) {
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
        let total = s.sessions_before_long;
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
            let caption = if self.phase == Phase::Focus {
                format!("Session {} of {}", (self.cycle + 1).min(total), total)
            } else {
                format!("{} of {} focus sessions done", self.cycle.min(total), total)
            };
            ui::dim(ui, &caption);
        });
        ui.add_space(6.0);

        // 4. Controls
        let controls_w = ui::row_width(ui, 3, 90.0);
        ui::centered_block(ui, controls_w, |ui| {
            ui.horizontal(|ui| {
                let main = if self.running() { "Pause" } else { "Start" };
                let can_press = self.running() || !needs_task;
                if ui
                    .add_enabled(can_press, egui::Button::new(main).min_size(egui::vec2(90.0, 32.0)))
                    .clicked()
                {
                    if self.running() {
                        self.pause();
                    } else {
                        self.start();
                    }
                }
                if ui.add_sized([90.0, 32.0], egui::Button::new("Skip")).clicked() {
                    self.finish(env, false);
                }
                if ui.add_sized([90.0, 32.0], egui::Button::new("Reset")).clicked() {
                    self.log_partial(env.db);
                    self.recent_dirty = true;
                    let p = self.phase;
                    self.enter(p, env.settings, false);
                }
            });
        });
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
        if self.running() || session_started {
            ui.vertical_centered(|ui| ui::dim(ui, "Changes apply from the next phase."));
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

    #[test]
    fn skipping_focus_does_not_count() {
        let (p, c) = next_phase(Phase::Focus, 2, 4, false);
        assert_eq!((p, c), (Phase::Short, 2));
    }
}
