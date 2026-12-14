//! The Ripples screen: what to listen to and how it looks.

use crate::apps::{self, AppInfo};
use crate::audio;
use crate::settings::Settings;
use crate::style::{ASCII_SIZES, AsciiSet, COLORS, Look, MAX_CUSTOM, Quality, built_in_profiles, clean_name, readable};
use crate::ui;
use crate::visualizer::{Status, Visualizer};
use eframe::egui::{self, Color32, Key, Sense, vec2};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// State of the app list on the Ripples screen.
#[derive(Default)]
pub struct AppPicker {
    found: Vec<AppInfo>,
    /// Names of the output devices.
    devices: Vec<String>,
    /// Set while the list is being read on its own thread.
    pending: Option<Receiver<(Vec<AppInfo>, Vec<String>)>>,
    scanned: Option<Instant>,
    typed: String,
    profile_name: String,
    /// Why the last save didn't happen.
    profile_problem: Option<&'static str>,
}

impl AppPicker {
    const EVERY: Duration = Duration::from_secs(2);

    /// Keeps the list fresh while the screen is open.
    pub fn refresh(&mut self) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((found, devices)) => (self.found, self.devices) = (found, devices),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
        if self.scanned.is_none_or(|t| t.elapsed() >= Self::EVERY) {
            self.scanned = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send((apps::scan(), audio::output_devices()));
            });
            self.pending = Some(rx);
        }
    }

    pub fn next_wake(&self) -> Duration {
        if self.pending.is_some() { Duration::from_millis(100) } else { Self::EVERY }
    }
}

pub fn ui(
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
    visual.paint(ui.painter(), rect, s.style(), None);
    let message = match &status {
        Status::Off => Some("Switch the ripples on to see them here".to_string()),
        Status::NoApps => Some("Tick an app below".to_string()),
        Status::Quiet(Some(why)) => Some(why.clone()),
        Status::Quiet(None) if s.vis_only_apps => Some("Your app is silent. Is it paused or muted?".to_string()),
        // Not over a wave that is still settling.
        Status::Quiet(None) => (!visual.animating()).then(|| "Play some music".to_string()),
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
            ui::dim(ui, "Reacts to everything played through one output.");
            output_device(ui, s, &picker.devices);
            if let Some(problem) = visual.problem() {
                ui.label(egui::RichText::new(problem).color(ui::WARNING));
            }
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

    ui::card(ui, "Profiles", |ui| {
        profiles(ui, s, picker);
    });

    ui::card(ui, "Look", |ui| {
        egui::Grid::new("ripple_look").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
            ui.label("Style");
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    for look in Look::ALL {
                        ui.selectable_value(&mut s.vis_look, look, look.name()).on_hover_text(look.about());
                    }
                });
                ui::dim(ui, s.vis_look.about());
            });
            ui.end_row();

            if s.vis_look == Look::Ascii {
                ui.label("Characters");
                ui.horizontal_wrapped(|ui| {
                    for set in AsciiSet::ALL {
                        ui.selectable_value(&mut s.vis_ascii.set, set, set.name());
                    }
                });
                ui.end_row();

                ui.label("Layout");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut s.vis_ascii.columns, false, "Ring");
                    ui.selectable_value(&mut s.vis_ascii.columns, true, "Columns");
                });
                ui.end_row();

                ui.label("Text size");
                ui.add(egui::Slider::new(&mut s.vis_ascii.size, ASCII_SIZES));
                ui.end_row();
            }

            ui.label("Colour");
            ui.vertical(|ui| colours(ui, s));
            ui.end_row();

            ui.label("Strength");
            ui.add(egui::Slider::new(&mut s.vis_strength, 10..=100).suffix("%"));
            ui.end_row();

            ui.label("Performance");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    for q in Quality::ALL {
                        ui.selectable_value(&mut s.vis_quality, q, q.name()).on_hover_text(q.about());
                    }
                });
                ui::dim(ui, s.vis_quality.about());
            });
            ui.end_row();
        });
    });

    ui::dim(ui, "Only listens while switched on. Nothing is recorded; each moment of sound is reduced to a few numbers and discarded.");
}

/// The colour swatches, and the editor when one of your own is picked.
fn colours(ui: &mut egui::Ui, s: &mut Settings) {
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        let own = s.vis_palettes.iter().map(|c| (c.name.as_str(), c.low, c.high));
        for (i, (name, low, high)) in COLORS.into_iter().chain(own).enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
            let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
            let p = ui.painter();
            p.circle_filled(r.center(), 10.0, rgb(low));
            p.circle_filled(r.center() + vec2(3.0, -3.0), 5.0, rgb(high));
            if s.vis_color == i {
                p.circle_stroke(r.center(), 13.0, egui::Stroke::new(2.0, ui.visuals().strong_text_color()));
            }
            if resp.on_hover_text(name).clicked() {
                pick = Some(i);
            }
        }
        if s.vis_palettes.len() < MAX_CUSTOM && ui.button("+").on_hover_text("Make your own").clicked() {
            s.add_palette();
        }
    });
    if let Some(i) = pick {
        s.vis_color = i;
    }
    let dark = s.dark_mode;
    let Some(own) = s.vis_color.checked_sub(COLORS.len()).and_then(|i| s.vis_palettes.get_mut(i)) else {
        return;
    };
    let mut delete = false;
    ui.horizontal(|ui| {
        ui.color_edit_button_srgb(&mut own.low);
        ui.label("low notes");
        ui.color_edit_button_srgb(&mut own.high);
        ui.label("high notes");
        delete = ui.button("Delete").clicked();
    });
    if readable(own.low, dark) != own.low || readable(own.high, dark) != own.high {
        let how = if dark { "lighter" } else { "darker" };
        ui::dim(ui, &format!("Drawn a little {how} than picked, so it stays visible."));
    }
    if delete {
        s.delete_palette();
    }
}

/// Built-in and saved looks, and saving the current one.
fn profiles(ui: &mut egui::Ui, s: &mut Settings, picker: &mut AppPicker) {
    let mut apply = None;
    let mut delete = None;
    ui.horizontal_wrapped(|ui| {
        for p in built_in_profiles() {
            if ui.selectable_label(s.matches(&p), &p.name).clicked() {
                apply = Some(p);
            }
        }
        for (i, p) in s.vis_profiles.iter().enumerate() {
            let button = ui.selectable_label(s.matches(p), &p.name).on_hover_text("Right-click to delete");
            if button.clicked() {
                apply = Some(p.clone());
            }
            button.context_menu(|ui| {
                if ui.button("Delete").clicked() {
                    delete = Some(i);
                }
            });
        }
    });
    if let Some(p) = apply {
        s.apply_profile(&p);
    }
    if let Some(i) = delete {
        s.vis_profiles.remove(i);
    }
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(&mut picker.profile_name)
                .hint_text("Name this look")
                .desired_width(200.0),
        );
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if ui.button("Save current").clicked() || entered {
            picker.profile_problem = match clean_name(&picker.profile_name) {
                None => Some("Type a name first."),
                Some(name) if built_in_profiles().iter().any(|p| p.name == name) => {
                    Some("That name belongs to a built-in profile.")
                }
                Some(name) if s.save_profile(name.clone()) => {
                    picker.profile_name.clear();
                    None
                }
                Some(_) => Some("No room left. Right-click a saved profile to delete it."),
            };
        }
    });
    if let Some(problem) = picker.profile_problem {
        ui.label(egui::RichText::new(problem).color(ui::WARNING));
    }
    ui::dim(ui, "A profile keeps the style, colours, strength and ASCII options.");
}

/// Which speakers or headphones to listen to.
fn output_device(ui: &mut egui::Ui, s: &mut Settings, devices: &[String]) {
    const DEFAULT: &str = "Windows default";
    ui.horizontal(|ui| {
        ui.label("Output");
        let shown = if s.vis_device.is_empty() { DEFAULT } else { &s.vis_device };
        egui::ComboBox::from_id_salt("output_device").width(280.0).selected_text(shown.to_string()).show_ui(ui, |ui| {
            ui.selectable_value(&mut s.vis_device, String::new(), DEFAULT);
            for device in devices {
                ui.selectable_value(&mut s.vis_device, device.clone(), device);
            }
        });
    });
}
