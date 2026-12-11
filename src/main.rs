#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alert;
mod app;
mod clock;
mod db;
mod pomodoro;
mod settings;
mod stats;
mod stopwatch;
mod timer;
mod ui;
mod util;

fn main() -> eframe::Result {
    let db = match db::Db::open() {
        Ok(db) => db,
        Err(e) => {
            eprintln!("Couldn't open the database: {e}");
            std::process::exit(1);
        }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Tempo")
            .with_inner_size([940.0, 640.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Tempo",
        options,
        Box::new(|_cc| Ok(Box::new(app::App::new(db)))),
    )
}
