use crate::settings::Settings;
use crate::ui;
use chrono::{Local, Utc};
use chrono_tz::Tz;
use eframe::egui::{self, Align, Layout, Ui, vec2};

#[derive(Default)]
pub struct ClockView {
    new_zone: String,
    error: Option<String>,
}

const TIME_W: f32 = 120.0;
const DATE_W: f32 = 110.0;
const BTN_W: f32 = 76.0;
const ROW_H: f32 = 28.0;

impl ClockView {
    pub fn ui(&mut self, ui: &mut Ui, s: &mut Settings) {
        let now = Local::now();
        let fmt = if s.use_24h { "%H:%M:%S" } else { "%I:%M:%S %p" };
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui::big_time(ui, &now.format(fmt).to_string(), 72.0);
            ui.add_space(4.0);
            ui::dim(ui, &now.format("%A, %-d %B %Y").to_string());
            ui.add_space(20.0);
            ui.checkbox(&mut s.use_24h, "24-hour clock");
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("World clocks").size(16.0));
            ui.add_space(8.0);
        });

        let tfmt = if s.use_24h { "%H:%M" } else { "%I:%M %p" };
        let utc = Utc::now();
        let spacing = ui.spacing().item_spacing.x;
        // The city column mirrors date + button, so the time column sits exactly on
        // the centre line, under the big clock.
        let city_w = DATE_W + spacing + BTN_W;
        let row_w = city_w + TIME_W + DATE_W + BTN_W + 3.0 * spacing;
        let mut remove: Option<usize> = None;

        ui::centered_block(ui, row_w, |ui| {
            for (i, name) in s.world_clocks.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (city, time, date) = match name.parse::<Tz>() {
                        Ok(tz) => {
                            let t = utc.with_timezone(&tz);
                            (
                                name.rsplit('/').next().unwrap_or(name).replace('_', " "),
                                t.format(tfmt).to_string(),
                                t.format("%a %-d %b").to_string(),
                            )
                        }
                        Err(_) => (name.clone(), "unknown zone".to_string(), String::new()),
                    };
                    ui::cell(ui, vec2(city_w, ROW_H), Layout::right_to_left(Align::Center), |ui| {
                        ui.label(city);
                    });
                    ui::cell(ui, vec2(TIME_W, ROW_H), Layout::top_down(Align::Center), |ui| {
                        ui.label(egui::RichText::new(time).monospace().size(18.0).strong());
                    });
                    ui::cell(ui, vec2(DATE_W, ROW_H), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(egui::RichText::new(date).weak());
                    });
                    if ui.add_sized([BTN_W, 24.0], egui::Button::new("Remove")).clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            s.world_clocks.remove(i);
        }

        ui.add_space(10.0);
        let add_w = 220.0 + spacing + 90.0;
        ui::centered_block(ui, add_w, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [220.0, 28.0],
                    egui::TextEdit::singleline(&mut self.new_zone).hint_text("Asia/Kolkata"),
                );
                if ui.add_sized([90.0, 28.0], egui::Button::new("Add clock")).clicked() {
                    let name = self.new_zone.trim().to_string();
                    match name.parse::<Tz>() {
                        Ok(_) if s.world_clocks.contains(&name) => {
                            self.error = Some("That clock is already added.".into());
                        }
                        Ok(_) => {
                            s.world_clocks.push(name);
                            self.new_zone.clear();
                            self.error = None;
                        }
                        Err(_) => {
                            self.error =
                                Some("Use a zone name like Europe/Paris or Australia/Sydney.".into());
                        }
                    }
                }
            });
        });
        if let Some(e) = &self.error {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(e).color(ui::DANGER));
            });
        }
    }
}
