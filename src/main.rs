#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alert;
mod db;
mod settings;
mod ui;
mod util;

use eframe::egui;

struct Placeholder;

impl eframe::App for Placeholder {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.label("Tempo");
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Tempo").with_inner_size([940.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native("Tempo", options, Box::new(|_cc| Ok(Box::new(Placeholder))))
}
