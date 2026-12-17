#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alert;
mod app;
mod apps;
mod audio;
mod clock;
mod db;
mod glance;
mod hotkeys;
mod mini;
mod notify;
mod pomodoro;
mod recovery;
mod review;
mod ripples;
mod routine;
mod session;
mod settings;
mod sound;
mod startup;
mod stats;
mod stopwatch;
mod style;
mod timer;
mod tray;
mod update;
mod ui;
mod util;
mod visualizer;

/// A small ring icon for the window and taskbar, drawn in code so there is no
/// image file to ship.
fn app_icon() -> eframe::egui::IconData {
    const N: usize = 64;
    let mut rgba = vec![0u8; N * N * 4];
    let c = (N as f32 - 1.0) / 2.0;
    let (r_out, r_in) = (28.0f32, 19.0f32);
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - c, y as f32 - c);
            let d = (dx * dx + dy * dy).sqrt();
            // 1 inside the ring, fading over one pixel at both edges
            let cover = ((r_out - d).clamp(0.0, 1.0)).min((d - r_in).clamp(0.0, 1.0));
            if cover <= 0.0 {
                continue;
            }
            // angle from 12 o'clock, clockwise, as a fraction of a turn
            let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
            let (r, g, b) = if turn < 0.7 { (55, 138, 221) } else { (90, 90, 96) };
            let i = (y * N + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[r, g, b, (cover * 255.0) as u8]);
        }
    }
    eframe::egui::IconData { rgba, width: N as u32, height: N as u32 }
}

fn main() -> eframe::Result {
    // Started at sign-in: stay out of the way until the tray icon is clicked.
    let background = std::env::args().any(|a| a == "--background");
    let can_hide = cfg!(windows) || std::env::var_os("TEMPO_FAKE_TRAY").is_some();
    let db = db::Db::open_or_temporary();
    // Only one Tempo at a time looks after the open session, so a second window
    // never mistakes the first one's timer for a crashed one. The lock goes
    // away by itself however the app ends.
    let lock = std::fs::File::create(db::data_dir().join("tempo.lock")).ok();
    let primary = db.persistent && lock.as_ref().is_some_and(|f| f.try_lock().is_ok());
    #[cfg(feature = "wgpu")]
    let renderer = eframe::Renderer::Wgpu;
    #[cfg(not(feature = "wgpu"))]
    let renderer = eframe::Renderer::Glow;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Tempo")
            .with_visible(!(background && can_hide))
            .with_inner_size([940.0, 640.0])
            .with_min_inner_size([760.0, 520.0])
            .with_icon(app_icon()),
        renderer,
        ..Default::default()
    };
    eframe::run_native(
        "Tempo",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(db, &cc.egui_ctx, background, primary)))),
    )?;
    drop(lock);
    Ok(())
}
