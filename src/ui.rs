use eframe::egui::{self, Align2, Color32, FontId, Sense, Shape, Stroke, Ui, vec2};
use std::f32::consts::{PI, TAU};

pub const ACCENT: Color32 = Color32::from_rgb(55, 138, 221);
pub const BREAK: Color32 = Color32::from_rgb(99, 153, 34);
pub const LONG_BREAK: Color32 = Color32::from_rgb(29, 158, 117);
pub const DANGER: Color32 = Color32::from_rgb(226, 75, 74);

/// Large monospace readout, centred.
pub fn big_time(ui: &mut Ui, text: &str, size: f32) {
    ui.label(egui::RichText::new(text).monospace().size(size));
}

pub fn dim(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(ui.visuals().weak_text_color()));
}

/// A progress ring with a time readout and a small caption inside.
pub fn ring(ui: &mut Ui, diameter: f32, fraction: f32, color: Color32, text: &str, caption: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::hover());
    let painter = ui.painter_at(rect);
    let c = rect.center();
    let r = diameter / 2.0 - 8.0;
    let width = 8.0;
    let track = ui.visuals().widgets.inactive.bg_fill;
    painter.circle_stroke(c, r, Stroke::new(width, track));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let n = ((fraction * 160.0).ceil() as usize).max(2);
        let points: Vec<_> = (0..=n)
            .map(|i| {
                let a = -PI / 2.0 + TAU * fraction * (i as f32 / n as f32);
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(width, color)));
    }
    painter.text(
        c - vec2(0.0, 10.0),
        Align2::CENTER_CENTER,
        text,
        FontId::monospace(diameter * 0.2),
        ui.visuals().strong_text_color(),
    );
    painter.text(
        c + vec2(0.0, diameter * 0.15),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(14.0),
        ui.visuals().weak_text_color(),
    );
}

/// Draws a row of dots; the first `filled` are solid.
pub fn dots(ui: &mut Ui, total: u32, filled: u32, color: Color32) {
    let size = 12.0;
    let gap = 8.0;
    let width = total as f32 * size + (total.saturating_sub(1)) as f32 * gap;
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(1.0), size), Sense::hover());
    let painter = ui.painter_at(rect);
    for i in 0..total {
        let center = egui::pos2(
            rect.left() + size / 2.0 + i as f32 * (size + gap),
            rect.center().y,
        );
        if i < filled {
            painter.circle_filled(center, size / 2.0, color);
        } else {
            painter.circle_stroke(
                center,
                size / 2.0 - 0.5,
                Stroke::new(1.0, ui.visuals().widgets.noninteractive.fg_stroke.color),
            );
        }
    }
}
