use crate::app::Env;
use crate::settings::Settings;
use crate::ui;
use crate::util::fmt_countdown;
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

fn phase_len(phase: Phase, s: &Settings) -> Duration {
    let mins = match phase {
        Phase::Focus => s.focus_min,
        Phase::Short => s.short_min,
        Phase::Long => s.long_min,
    };
    Duration::from_secs(mins as u64 * 60)
}

pub struct Pomodoro {
    phase: Phase,
    cycle: u32,
    label: String,
    total: Duration,
    paused_left: Duration,
    deadline: Option<Instant>,
    started_unix: i64,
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
    fn log_partial(&self, env: &Env) {
        if self.phase == Phase::Focus && self.elapsed() >= Duration::from_secs(60) {
            env.db.log_session(
                "pomodoro",
                &self.label,
                self.started_unix,
                self.elapsed().as_secs() as i64,
                false,
            );
        }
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
                self.log_partial(env);
            }
        }
        let was = self.phase;
        let (next, cycle) = next_phase(was, self.cycle, s.sessions_before_long, completed);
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

    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env) {
        let color = match self.phase {
            Phase::Focus => ui::ACCENT,
            Phase::Short => ui::BREAK,
            Phase::Long => ui::LONG_BREAK,
        };
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(self.phase.name()).color(color).size(16.0));
            ui.add_space(6.0);
            let frac = if self.total.is_zero() {
                0.0
            } else {
                self.elapsed().as_secs_f32() / self.total.as_secs_f32()
            };
            ui::ring(ui, 260.0, frac, color, &fmt_countdown(self.remaining()), "remaining");
            ui.add_space(10.0);
            ui::dots(ui, env.settings.sessions_before_long, self.cycle, color);
            ui.add_space(4.0);
            ui::dim(
                ui,
                &format!("{} of {} before a long break", self.cycle, env.settings.sessions_before_long),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 300.0).max(0.0) / 2.0);
                ui.label("Task");
                ui.add(
                    egui::TextEdit::singleline(&mut self.label)
                        .hint_text("What are you working on?")
                        .desired_width(240.0),
                );
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 270.0).max(0.0) / 2.0);
                let main = if self.running() { "Pause" } else { "Start" };
                if ui.add_sized([90.0, 32.0], egui::Button::new(main)).clicked() {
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
                    self.log_partial(env);
                    let p = self.phase;
                    self.enter(p, env.settings, false);
                }
            });
        });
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
    fn skipping_focus_does_not_count() {
        let (p, c) = next_phase(Phase::Focus, 2, 4, false);
        assert_eq!((p, c), (Phase::Short, 2));
    }
}
