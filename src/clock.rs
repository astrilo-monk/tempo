use crate::app::Env;
use crate::ui;
use chrono::{Local, Utc};
use chrono_tz::Tz;
use eframe::egui::{self, Ui};

#[derive(Default)]
pub struct ClockView {
    new_zone: String,
    error: Option<String>,
}

impl ClockView {
    /// Returns true if the settings changed and need saving.
    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env, settings: &mut crate::settings::Settings) -> bool {
        let mut changed = false;
        let _ = env;
        let now = Local::now();
        let fmt = if settings.use_24h { "%H:%M:%S" } else { "%I:%M:%S %p" };
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui::big_time(ui, &now.format(fmt).to_string(), 72.0);
            ui.add_space(4.0);
            ui::dim(ui, &now.format("%A, %-d %B %Y").to_string());
            ui.add_space(20.0);
            if ui
                .checkbox(&mut settings.use_24h, "24-hour clock")
                .changed()
            {
                changed = true;
            }
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("World clocks").size(16.0));
            ui.add_space(8.0);
        });

        let mut remove: Option<usize> = None;
        let tfmt = if settings.use_24h { "%H:%M" } else { "%I:%M %p" };
        let utc = Utc::now();
        ui.vertical_centered(|ui| {
            egui::Grid::new("world").num_columns(4).spacing([30.0, 8.0]).show(ui, |ui| {
                for (i, name) in settings.world_clocks.iter().enumerate() {
                    match name.parse::<Tz>() {
                        Ok(tz) => {
                            let t = utc.with_timezone(&tz);
                            let city = name.rsplit('/').next().unwrap_or(name).replace('_', " ");
                            ui.label(city);
                            ui.label(egui::RichText::new(t.format(tfmt).to_string()).monospace().size(18.0));
                            ui.label(egui::RichText::new(t.format("%a %-d %b").to_string()).weak());
                        }
                        Err(_) => {
                            ui.label(name);
                            ui.label("unknown zone");
                            ui.label("");
                        }
                    }
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 360.0).max(0.0) / 2.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_zone)
                        .hint_text("Asia/Kolkata")
                        .desired_width(220.0),
                );
                if ui.button("Add clock").clicked() {
                    let name = self.new_zone.trim().to_string();
                    match name.parse::<Tz>() {
                        Ok(_) if settings.world_clocks.contains(&name) => {
                            self.error = Some("That clock is already added.".into());
                        }
                        Ok(_) => {
                            settings.world_clocks.push(name);
                            self.new_zone.clear();
                            self.error = None;
                            changed = true;
                        }
                        Err(_) => {
                            self.error = Some("Use a zone name like Europe/Paris or Australia/Sydney.".into());
                        }
                    }
                }
            });
            if let Some(e) = &self.error {
                ui.label(egui::RichText::new(e).color(ui::DANGER));
            }
        });
        if let Some(i) = remove {
            settings.world_clocks.remove(i);
            changed = true;
        }
        changed
    }
}
