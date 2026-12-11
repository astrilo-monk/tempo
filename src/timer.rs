use crate::app::Env;
use crate::ui;
use crate::util::fmt_countdown;
use chrono::Utc;
use eframe::egui::{self, Ui};
use std::time::{Duration, Instant};

struct Item {
    label: String,
    total: Duration,
    paused_left: Duration,
    deadline: Option<Instant>,
    started_unix: i64,
    done: bool,
}

impl Item {
    fn remaining(&self) -> Duration {
        match self.deadline {
            Some(d) => d.saturating_duration_since(Instant::now()),
            None => self.paused_left,
        }
    }
    fn running(&self) -> bool {
        self.deadline.is_some()
    }
}

pub struct Timers {
    items: Vec<Item>,
    new_h: u32,
    new_m: u32,
    new_s: u32,
    new_label: String,
}

impl Default for Timers {
    fn default() -> Self {
        Self { items: Vec::new(), new_h: 0, new_m: 10, new_s: 0, new_label: String::new() }
    }
}

impl Timers {
    pub fn any_running(&self) -> bool {
        self.items.iter().any(|i| i.running())
    }

    fn add(&mut self, secs: u64, label: &str, start: bool) {
        if secs == 0 {
            return;
        }
        let total = Duration::from_secs(secs);
        let mut item = Item {
            label: label.trim().to_string(),
            total,
            paused_left: total,
            deadline: None,
            started_unix: Utc::now().timestamp(),
            done: false,
        };
        if start {
            item.deadline = Some(Instant::now() + total);
        }
        self.items.push(item);
    }

    pub fn tick(&mut self, env: &mut Env) {
        let now = Instant::now();
        for item in &mut self.items {
            if let Some(d) = item.deadline {
                if now >= d {
                    item.deadline = None;
                    item.paused_left = Duration::ZERO;
                    item.done = true;
                    env.db.log_session(
                        "timer",
                        &item.label,
                        item.started_unix,
                        item.total.as_secs() as i64,
                        true,
                    );
                    let name = if item.label.is_empty() { "Timer".to_string() } else { item.label.clone() };
                    env.notices.push(format!("{name} finished ({})", fmt_countdown(item.total)));
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, _env: &mut Env) {
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new("New timer").size(16.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 330.0).max(0.0) / 2.0);
                for (secs, name) in [(300u64, "5 min"), (600, "10 min"), (1500, "25 min"), (3600, "1 hour")] {
                    if ui.button(name).clicked() {
                        let label = self.new_label.clone();
                        self.add(secs, &label, true);
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 470.0).max(0.0) / 2.0);
                ui.add(egui::DragValue::new(&mut self.new_h).range(0..=99).suffix(" h"));
                ui.add(egui::DragValue::new(&mut self.new_m).range(0..=59).suffix(" m"));
                ui.add(egui::DragValue::new(&mut self.new_s).range(0..=59).suffix(" s"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_label)
                        .hint_text("Label (optional)")
                        .desired_width(150.0),
                );
                if ui.button("Start timer").clicked() {
                    let secs = self.new_h as u64 * 3600 + self.new_m as u64 * 60 + self.new_s as u64;
                    let label = self.new_label.clone();
                    self.add(secs, &label, true);
                }
            });
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(6.0);
            if self.items.is_empty() {
                ui::dim(ui, "No timers yet. Pick a preset or set a time above.");
            }
        });

        let mut remove: Option<usize> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, item) in self.items.iter_mut().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let title = if item.label.is_empty() { "Timer" } else { item.label.as_str() };
                            ui.label(egui::RichText::new(title).size(14.0));
                            let color = if item.done { ui::BREAK } else { ui.visuals().text_color() };
                            ui.label(
                                egui::RichText::new(if item.done {
                                    "Done".to_string()
                                } else {
                                    fmt_countdown(item.remaining())
                                })
                                .monospace()
                                .size(34.0)
                                .color(color),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(idx);
                            }
                            if ui.button("Reset").clicked() {
                                item.deadline = None;
                                item.paused_left = item.total;
                                item.done = false;
                            }
                            if !item.done {
                                let main = if item.running() { "Pause" } else { "Resume" };
                                if ui.button(main).clicked() {
                                    if let Some(d) = item.deadline.take() {
                                        item.paused_left = d.saturating_duration_since(Instant::now());
                                    } else {
                                        item.deadline = Some(Instant::now() + item.paused_left);
                                    }
                                }
                            } else if ui.button("Restart").clicked() {
                                item.paused_left = item.total;
                                item.deadline = Some(Instant::now() + item.total);
                                item.started_unix = Utc::now().timestamp();
                                item.done = false;
                            }
                        });
                    });
                    let frac = 1.0
                        - (item.remaining().as_secs_f32() / item.total.as_secs_f32().max(1.0));
                    ui.add(egui::ProgressBar::new(frac.clamp(0.0, 1.0)).desired_height(6.0));
                });
                ui.add_space(6.0);
            }
        });
        if let Some(i) = remove {
            self.items.remove(i);
        }
    }
}
