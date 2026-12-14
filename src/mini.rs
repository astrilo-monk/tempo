//! The floating mini timer: a small window that shows what is running, the
//! time left, the task, and Pause / Stop. Closing it only hides it.

use crate::glance::{Glance, Tool, clip};
use crate::tray::Command;
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};

pub const SIZE: Vec2 = vec2(252.0, 140.0);

#[derive(Default)]
pub struct Mini {
    pub open: bool,
    /// Where the window was last, so it comes back in the same place.
    pos: Option<egui::Pos2>,
    /// True once the window has been drawn at least once.
    pub created: bool,
}

impl Mini {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.created = false;
        }
    }

    /// Draws the window while it is open. Returns what the buttons asked for.
    pub fn show(&mut self, ctx: &egui::Context, glance: Option<&Glance>, on_top: bool) -> Vec<Command> {
        let mut out = Vec::new();
        if !self.open {
            return out;
        }
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        let start = self.pos.unwrap_or_else(|| match monitor {
            Some(m) => pos2((m.x - SIZE.x - 24.0).max(0.0), 48.0),
            None => pos2(80.0, 80.0),
        });
        let mut builder = ViewportBuilder::default()
            .with_title("Tempo mini timer")
            .with_inner_size(SIZE)
            .with_position(start)
            .with_decorations(false)
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_taskbar(false);
        if on_top {
            builder = builder.with_always_on_top();
        }
        let mut close = false;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("tempo-mini"), builder, |ui, _class| {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close = true;
            }
            if let Some(r) = ui.ctx().input(|i| i.viewport().outer_rect) {
                self.pos = Some(r.min);
            }
            let frame = egui::Frame::new()
                .fill(ui.visuals().window_fill)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .inner_margin(10.0);
            egui::CentralPanel::default().frame(frame).show(ui, |ui| {
                // Drag from anywhere that isn't a button.
                let drag = ui.interact(ui.max_rect(), ui.make_persistent_id("mini_drag"), Sense::click_and_drag());
                if drag.drag_started() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }
                match glance {
                    Some(g) => body(ui, g, &mut out, &mut close),
                    None => idle(ui, &mut out, &mut close),
                }
            });
        });
        self.created = true;
        if close {
            self.open = false;
            self.created = false;
        }
        out
    }
}

fn header(ui: &mut egui::Ui, dot: Color32, title: &str, close: &mut bool) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.5, dot);
        ui.label(RichText::new(title).small().weak());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("×").on_hover_text("Hide the mini timer").clicked() {
                *close = true;
            }
        });
    });
}

fn body(ui: &mut egui::Ui, g: &Glance, out: &mut Vec<Command>, close: &mut bool) {
    let state = if g.running { g.what.clone() } else { format!("{} · paused", g.what) };
    header(ui, g.color, &state, close);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&g.time).monospace().size(30.0).color(g.color));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if g.label.is_empty() { String::new() } else { clip(&g.label, 18) };
            ui.add(egui::Label::new(RichText::new(label).weak()).truncate());
        });
    });
    if g.frac > 0.0 || g.what != "Stopwatch" {
        ui.add(egui::ProgressBar::new(g.frac).desired_height(4.0).fill(g.color));
    } else {
        ui.add_space(4.0);
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let main = if g.running { "Pause" } else { "Resume" };
        if ui.add_sized([80.0, 24.0], egui::Button::new(main)).clicked() {
            out.push(Command::ToggleRun);
        }
        let stop = match g.tool {
            Tool::Stopwatch => "Stop",
            Tool::Pomodoro => "Cancel",
            Tool::Timer => "Reset",
        };
        if ui.add_sized([80.0, 24.0], egui::Button::new(stop)).clicked() {
            out.push(Command::StopRun);
        }
        if ui.small_button("Open").on_hover_text("Show the full Tempo window").clicked() {
            out.push(Command::ShowWindow);
        }
    });
}

fn idle(ui: &mut egui::Ui, out: &mut Vec<Command>, close: &mut bool) {
    header(ui, Color32::GRAY, "Nothing running", close);
    ui.add_space(6.0);
    ui.label(RichText::new("Start a Pomodoro, timer or stopwatch and it shows up here.").weak());
    ui.add_space(6.0);
    if ui.small_button("Open Tempo").clicked() {
        out.push(Command::ShowWindow);
    }
}
