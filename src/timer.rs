use crate::app::Env;
use crate::glance::{Glance, Tool};
use crate::ui;
use crate::util::{fmt_countdown, until_next_second};
use chrono::Utc;
use eframe::egui::{self, Align, FontId, Layout, Ui, vec2};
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

/// The values in the "New timer" popup.
struct Draft {
    h: u32,
    m: u32,
    s: u32,
    name: String,
}

pub struct Timers {
    items: Vec<Item>,
    modal_open: bool,
    draft: Draft,
    error: Option<String>,
}

impl Default for Timers {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            modal_open: false,
            draft: Draft { h: 0, m: 10, s: 0, name: String::new() },
            error: None,
        }
    }
}

impl Timers {
    pub fn any_running(&self) -> bool {
        self.items.iter().any(|i| i.running())
    }

    /// When the display next needs to change, if any timer is running.
    pub fn next_wake(&self) -> Option<Duration> {
        self.items
            .iter()
            .filter(|i| i.running())
            .map(|i| until_next_second(i.remaining()))
            .min()
    }

    /// Text for the window title: the timer that finishes first.
    pub fn title_text(&self) -> Option<String> {
        let item = self
            .items
            .iter()
            .filter(|i| i.running())
            .min_by_key(|i| i.remaining())?;
        let name = if item.label.is_empty() { "Timer" } else { item.label.as_str() };
        Some(format!("{} · {}", fmt_countdown(item.remaining()), name))
    }

    fn soonest_running(&self) -> Option<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.running())
            .min_by_key(|(_, i)| i.remaining())
            .map(|(n, _)| n)
    }

    /// The running timer that finishes first, for the tray and mini timer.
    pub fn glance(&self) -> Option<Glance> {
        let item = &self.items[self.soonest_running()?];
        let total = item.total.as_secs_f32().max(1.0);
        Some(Glance {
            tool: Tool::Timer,
            what: "Timer".to_string(),
            label: item.label.clone(),
            time: fmt_countdown(item.remaining()),
            running: true,
            frac: (1.0 - item.remaining().as_secs_f32() / total).clamp(0.0, 1.0),
            color: ui::ACCENT,
        })
    }

    /// Pauses the timer that finishes first, or resumes a paused one when none
    /// is running. Returns false when there was nothing to do.
    pub fn toggle_active(&mut self) -> bool {
        if let Some(n) = self.soonest_running() {
            let item = &mut self.items[n];
            if let Some(d) = item.deadline.take() {
                item.paused_left = d.saturating_duration_since(Instant::now());
            }
            return true;
        }
        match self.items.iter_mut().find(|i| !i.done && !i.paused_left.is_zero()) {
            Some(item) => {
                item.deadline = Some(Instant::now() + item.paused_left);
                true
            }
            None => false,
        }
    }

    /// Stops the timer that finishes first and puts it back to its full length.
    pub fn stop_active(&mut self) -> bool {
        match self.soonest_running() {
            Some(n) => {
                let item = &mut self.items[n];
                item.deadline = None;
                item.paused_left = item.total;
                true
            }
            None => false,
        }
    }

    /// True when there is a paused timer that could be resumed.
    pub fn has_paused(&self) -> bool {
        self.items.iter().any(|i| !i.done && i.deadline.is_none() && !i.paused_left.is_zero())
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

    fn new_timer_popup(&mut self, ui: &mut Ui) {
        if !self.modal_open {
            return;
        }
        let ctx = ui.ctx().clone();
        let modal = egui::Modal::new(egui::Id::unique("new_timer_modal")).show(&ctx, |ui| {
            ui.set_width(340.0);
            ui.label(egui::RichText::new("New timer").size(18.0));
            ui.add_space(8.0);

            let spacing = ui.spacing().item_spacing.x;
            let row_w = 3.0 * 90.0 + 2.0 * 16.0 + 4.0 * spacing;
            ui::centered_block(ui, row_w, |ui| {
                ui.horizontal_top(|ui| {
                    let col = Layout::top_down(Align::Center);
                    let sep = Layout::top_down(Align::Center);
                    let d = &mut self.draft;
                    ui::cell(ui, vec2(90.0, 112.0), col, |ui| {
                        stepper(ui, &mut d.h, 99, false);
                        ui::dim(ui, "hours");
                    });
                    ui::cell(ui, vec2(16.0, 112.0), sep, |ui| {
                        ui.add_space(32.0);
                        ui.label(egui::RichText::new(":").size(28.0));
                    });
                    ui::cell(ui, vec2(90.0, 112.0), col, |ui| {
                        stepper(ui, &mut d.m, 59, true);
                        ui::dim(ui, "minutes");
                    });
                    ui::cell(ui, vec2(16.0, 112.0), sep, |ui| {
                        ui.add_space(32.0);
                        ui.label(egui::RichText::new(":").size(28.0));
                    });
                    ui::cell(ui, vec2(90.0, 112.0), col, |ui| {
                        stepper(ui, &mut d.s, 59, true);
                        ui::dim(ui, "seconds");
                    });
                });
            });

            ui.add_space(8.0);
            ui.add_sized(
                [340.0, 30.0],
                egui::TextEdit::singleline(&mut self.draft.name)
                    .hint_text("Timer name (optional)")
                    .char_limit(40),
            );
            if let Some(e) = &self.error {
                ui.label(egui::RichText::new(e).color(ui::DANGER));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let w = (340.0 - ui.spacing().item_spacing.x) / 2.0;
                if ui.add_sized([w, 32.0], egui::Button::new("Start timer")).clicked() {
                    let secs = self.draft.h as u64 * 3600
                        + self.draft.m as u64 * 60
                        + self.draft.s as u64;
                    if secs == 0 {
                        self.error = Some("Set a time greater than zero.".into());
                    } else {
                        let name = std::mem::take(&mut self.draft.name);
                        self.add(secs, &name, true);
                        self.modal_open = false;
                    }
                }
                if ui.add_sized([w, 32.0], egui::Button::new("Cancel")).clicked() {
                    self.modal_open = false;
                }
            });
        });
        if modal.should_close() {
            self.modal_open = false;
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, _env: &mut Env) {
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new("New timer").size(16.0));
            ui.add_space(6.0);
        });
        let row_w = ui::row_width(ui, 4, 80.0) + ui.spacing().item_spacing.x + 36.0;
        ui::centered_block(ui, row_w, |ui| {
            ui.horizontal(|ui| {
                for (secs, name) in [(300u64, "5 min"), (600, "10 min"), (1500, "25 min"), (3600, "1 hour")] {
                    if ui.add_sized([80.0, 30.0], egui::Button::new(name)).clicked() {
                        self.add(secs, "", true);
                    }
                }
                let plus = egui::Button::new(egui::RichText::new("+").size(16.0));
                if ui
                    .add_sized([36.0, 30.0], plus)
                    .on_hover_text("New custom timer")
                    .clicked()
                {
                    self.modal_open = true;
                    self.error = None;
                }
            });
        });
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        if self.items.is_empty() {
            ui.vertical_centered(|ui| {
                ui::dim(ui, "No timers yet. Pick a preset, or press + for a custom one.");
            });
        }
        self.new_timer_popup(ui);

        let mut remove: Option<usize> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, item) in self.items.iter_mut().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let title = if item.label.is_empty() { "Timer" } else { item.label.as_str() };
                            ui.label(egui::RichText::new(title).size(14.0));
                            let color = if item.done { ui::BREAK } else { ui.visuals().strong_text_color() };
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

/// Up arrow, a large two-digit value, down arrow. Minutes and seconds wrap around.
fn stepper(ui: &mut Ui, value: &mut u32, max: u32, wrap: bool) {
    if ui::arrow_button(ui, true).clicked() {
        *value = if *value >= max { if wrap { 0 } else { max } } else { *value + 1 };
    }
    ui.scope(|ui| {
        ui.style_mut().override_font_id = Some(FontId::monospace(34.0));
        ui.add_sized(
            [80.0, 44.0],
            egui::DragValue::new(value)
                .range(0..=max)
                .speed(0.1)
                .custom_formatter(|n, _| format!("{:02}", n as u32))
                .custom_parser(|text| text.trim().parse::<f64>().ok()),
        );
    });
    if ui::arrow_button(ui, false).clicked() {
        *value = if *value == 0 { if wrap { max } else { 0 } } else { *value - 1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_resume_and_stop_from_outside() {
        let mut t = Timers::default();
        assert!(!t.toggle_active() && !t.stop_active() && t.glance().is_none());
        t.add(600, "Tea", true);
        t.add(1200, "", true);
        // The one finishing first is in charge.
        let g = t.glance().unwrap();
        assert_eq!(g.label, "Tea");
        assert!(g.running);
        assert!(t.toggle_active()); // pause Tea
        assert!(t.has_paused());
        assert_eq!(t.glance().unwrap().label, ""); // now the other one leads
        assert!(t.stop_active()); // stop it: back to full length, paused
        assert!(t.glance().is_none());
        assert!(t.toggle_active()); // nothing running: resume a paused one
        assert!(t.glance().is_some());
    }
}
