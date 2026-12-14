use crate::app::Env;
use crate::glance::{Glance, Tool};
use crate::ui;
use crate::util::fmt_stopwatch;
use chrono::Utc;
use eframe::egui::{self, Ui};
use std::time::{Duration, Instant};

pub struct Lap {
    pub split: Duration,
    pub total: Duration,
}

#[derive(Default)]
pub struct Stopwatch {
    accumulated: Duration,
    running_since: Option<Instant>,
    started_unix: i64,
    laps: Vec<Lap>,
    label: String,
    saved_msg: Option<String>,
}

impl Stopwatch {
    pub fn running(&self) -> bool {
        self.running_since.is_some()
    }

    fn elapsed(&self) -> Duration {
        self.accumulated + self.running_since.map(|t| t.elapsed()).unwrap_or_default()
    }

    /// True once it has counted something, running or not.
    pub fn has_time(&self) -> bool {
        !self.elapsed().is_zero()
    }

    /// Pauses it if it is running. Keeps the time, so nothing is lost.
    pub fn pause(&mut self) {
        self.stop();
    }

    pub fn glance(&self) -> Option<Glance> {
        if !self.running() && !self.has_time() {
            return None;
        }
        Some(Glance {
            tool: Tool::Stopwatch,
            what: "Stopwatch".to_string(),
            label: self.label.trim().to_string(),
            time: fmt_stopwatch(self.elapsed()).chars().take_while(|c| *c != '.').collect(),
            running: self.running(),
            frac: 0.0,
            color: crate::ui::ACCENT,
        })
    }

    pub fn toggle(&mut self) {
        if self.running() {
            self.stop();
        } else {
            self.start();
        }
    }

    pub fn lap(&mut self) {
        if self.running() {
            self.lap_now();
        }
    }

    fn start(&mut self) {
        if self.running_since.is_none() {
            if self.elapsed().is_zero() {
                self.started_unix = Utc::now().timestamp();
            }
            self.running_since = Some(Instant::now());
            self.saved_msg = None;
        }
    }

    fn stop(&mut self) {
        if let Some(t) = self.running_since.take() {
            self.accumulated += t.elapsed();
        }
    }

    fn lap_now(&mut self) {
        let total = self.elapsed();
        let last = self.laps.last().map(|l| l.total).unwrap_or_default();
        self.laps.push(Lap { split: total.saturating_sub(last), total });
    }

    fn reset(&mut self) {
        *self = Stopwatch { label: std::mem::take(&mut self.label), ..Default::default() };
    }

    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env) {
        ui.vertical_centered(|ui| {
            ui.add_space(30.0);
            ui::big_time(ui, &fmt_stopwatch(self.elapsed()), 64.0);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 300.0).max(0.0) / 2.0);
                ui.label("Label");
                ui.add(
                    egui::TextEdit::singleline(&mut self.label)
                        .hint_text("Optional")
                        .desired_width(240.0),
                );
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 400.0).max(0.0) / 2.0);
                let main = if self.running() { "Stop" } else { "Start" };
                if crate::ui::primary_button(ui, true, main, crate::ui::ACCENT, egui::vec2(90.0, 32.0)).clicked() {
                    if self.running() {
                        self.stop();
                    } else {
                        self.start();
                    }
                }
                if ui
                    .add_enabled(self.running(), egui::Button::new("Lap").min_size(egui::vec2(90.0, 32.0)))
                    .clicked()
                {
                    self.lap_now();
                }
                let can_save = !self.running() && !self.elapsed().is_zero();
                if ui
                    .add_enabled(can_save, egui::Button::new("Save").min_size(egui::vec2(90.0, 32.0)))
                    .clicked()
                {
                    let secs = self.elapsed().as_secs() as i64;
                    env.db.log_session("stopwatch", &self.label, self.started_unix, secs, true);
                    self.saved_msg = Some(format!("Saved {} to your history", fmt_stopwatch(self.elapsed())));
                    self.reset();
                }
                if ui.add_sized([90.0, 32.0], egui::Button::new("Reset")).clicked() {
                    self.reset();
                }
            });
            if let Some(msg) = &self.saved_msg {
                ui.add_space(8.0);
                ui::dim(ui, msg);
            }
            ui.add_space(16.0);
            if !self.laps.is_empty() {
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    egui::Grid::new("laps").num_columns(3).spacing([40.0, 6.0]).show(ui, |ui| {
                        let best = self.laps.iter().map(|l| l.split).min();
                        let worst = self.laps.iter().map(|l| l.split).max();
                        for (i, lap) in self.laps.iter().enumerate().rev() {
                            ui.label(format!("Lap {}", i + 1));
                            let mut t = egui::RichText::new(fmt_stopwatch(lap.split)).monospace();
                            if self.laps.len() > 1 {
                                if Some(lap.split) == best {
                                    t = t.color(ui::BREAK);
                                } else if Some(lap.split) == worst {
                                    t = t.color(ui::DANGER);
                                }
                            }
                            ui.label(t);
                            ui.label(egui::RichText::new(fmt_stopwatch(lap.total)).monospace().weak());
                            ui.end_row();
                        }
                    });
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pausing_keeps_the_time() {
        let mut w = Stopwatch::default();
        assert!(w.glance().is_none());
        w.toggle();
        std::thread::sleep(Duration::from_millis(30));
        w.pause();
        let g = w.glance().unwrap();
        assert!(!g.running);
        assert!(w.has_time());
        w.pause(); // harmless when already paused
        assert!(w.glance().is_some());
    }
}
