use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Layout, Rect, Response, Sense, Shape, Stroke,
    Ui, UiBuilder, Vec2, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

pub const ACCENT: Color32 = Color32::from_rgb(55, 138, 221);
pub const BREAK: Color32 = Color32::from_rgb(99, 153, 34);
pub const LONG_BREAK: Color32 = Color32::from_rgb(29, 158, 117);
pub const DANGER: Color32 = Color32::from_rgb(226, 75, 74);
pub const WARNING: Color32 = Color32::from_rgb(239, 159, 39);

/// Large monospace readout.
pub fn big_time(ui: &mut Ui, text: &str, size: f32) {
    ui.label(
        egui::RichText::new(text)
            .monospace()
            .size(size)
            .color(ui.visuals().strong_text_color()),
    );
}

pub fn dim(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(ui.visuals().weak_text_color()));
}

/// Places `add` in a block of exactly `width`, centred in the space that is left.
/// Rows inside are left-aligned within the block, so give it the width of the
/// content (for example three 90 px buttons plus their spacing).
pub fn centered_block<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_rect_before_wrap();
    let w = width.min(avail.width());
    let rect = Rect::from_min_size(
        pos2(avail.center().x - w / 2.0, avail.top()),
        vec2(w, avail.height()),
    );
    ui.scope_builder(
        UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_width(w);
            add(ui)
        },
    )
    .inner
}

/// A fixed-size cell, so columns line up whatever their text says.
pub fn cell<R>(ui: &mut Ui, size: Vec2, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_size(size);
        add(ui)
    })
    .inner
}

/// Width of `n` equal items of `item_w` with the default spacing between them.
pub fn row_width(ui: &Ui, n: usize, item_w: f32) -> f32 {
    n as f32 * item_w + n.saturating_sub(1) as f32 * ui.spacing().item_spacing.x
}

/// A progress ring with a time readout and a small caption inside. The track and
/// the arc are drawn the same way, so they always sit on the same line, and the
/// whole thing is centred on the middle of the available width.
pub fn ring(ui: &mut Ui, diameter: f32, fraction: f32, color: Color32, text: &str, caption: &str) {
    let width_avail = ui.available_width().max(diameter);
    let (rect, _) = ui.allocate_exact_size(vec2(width_avail, diameter), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let stroke_w = 10.0;
    let r = diameter / 2.0 - stroke_w;
    let at = |angle: f32| c + vec2(angle.cos(), angle.sin()) * r;

    let track: Vec<_> = (0..180).map(|i| at(TAU * i as f32 / 180.0)).collect();
    painter.add(Shape::closed_line(
        track,
        Stroke::new(stroke_w, ui.visuals().widgets.inactive.bg_fill),
    ));

    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let n = ((fraction * 180.0).ceil() as usize).max(4);
        let arc: Vec<_> = (0..=n)
            .map(|i| at(-PI / 2.0 + TAU * fraction * (i as f32 / n as f32)))
            .collect();
        let (first, last) = (arc[0], arc[n]);
        painter.add(Shape::line(arc, Stroke::new(stroke_w, color)));
        painter.circle_filled(first, stroke_w / 2.0, color);
        painter.circle_filled(last, stroke_w / 2.0, color);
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dot {
    /// A finished focus session: solid.
    Done,
    /// The session in progress: outlined, and filled like a pie as time passes.
    Active { progress: f32 },
    /// A session still to come: outline only.
    Todo,
}

/// A pie slice from 12 o'clock clockwise, as a filled polygon.
fn pie(center: egui::Pos2, radius: f32, fraction: f32, color: Color32) -> Shape {
    let fraction = fraction.clamp(0.0, 1.0);
    let n = ((fraction * 48.0).ceil() as usize).max(2);
    let mut pts = vec![center];
    for i in 0..=n {
        let a = -PI / 2.0 + TAU * fraction * (i as f32 / n as f32);
        pts.push(center + vec2(a.cos(), a.sin()) * radius);
    }
    Shape::convex_polygon(pts, color, Stroke::NONE)
}

/// A centred row of session dots.
pub fn dots(ui: &mut Ui, states: &[Dot], color: Color32) {
    let size = 14.0;
    let gap = 10.0;
    let n = states.len().max(1) as f32;
    let total = n * size + (n - 1.0) * gap;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), size + 2.0), Sense::hover());
    let painter = ui.painter();
    let left = rect.center().x - total / 2.0;
    let idle = ui.visuals().widgets.noninteractive.fg_stroke.color;
    for (i, state) in states.iter().enumerate() {
        let center = pos2(left + size / 2.0 + i as f32 * (size + gap), rect.center().y);
        let radius = size / 2.0 - 1.0;
        match state {
            Dot::Done => {
                painter.circle_filled(center, radius, ACCENT);
            }
            Dot::Active { progress } => {
                if *progress > 0.0 {
                    painter.add(pie(center, radius, *progress, color));
                }
                painter.circle_stroke(center, radius, Stroke::new(1.8, color));
            }
            Dot::Todo => {
                painter.circle_stroke(center, radius, Stroke::new(1.2, idle));
            }
        }
    }
}

/// A small chevron button used to step a value up or down.
pub fn arrow_button(ui: &mut Ui, up: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(56.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let c = rect.center();
    let (w, h) = (6.5, 3.5);
    let pts = if up {
        vec![pos2(c.x - w, c.y + h), pos2(c.x, c.y - h), pos2(c.x + w, c.y + h)]
    } else {
        vec![pos2(c.x - w, c.y - h), pos2(c.x, c.y + h), pos2(c.x + w, c.y - h)]
    };
    ui.painter()
        .add(Shape::line(pts, Stroke::new(1.8, ui.visuals().text_color())));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
