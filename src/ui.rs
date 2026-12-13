use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Layout, Rect, Response, Sense, Shape, Stroke,
    Ui, UiBuilder, Vec2, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

pub const ACCENT: Color32 = Color32::from_rgb(79, 140, 255);
pub const BREAK: Color32 = Color32::from_rgb(108, 190, 92);
pub const LONG_BREAK: Color32 = Color32::from_rgb(38, 180, 150);
pub const DANGER: Color32 = Color32::from_rgb(226, 75, 74);
pub const WARNING: Color32 = Color32::from_rgb(239, 159, 39);

/// Colours, corners and spacing for the whole app.
pub fn theme(ctx: &egui::Context, dark: bool) {
    let rgb = Color32::from_rgb;
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    // background, side panel, card, button, hovered button, outline, text, quiet text
    let [bg, side, card, button, hover, line, text, weak] = if dark {
        [rgb(13, 15, 21), rgb(18, 21, 29), rgb(22, 26, 36), rgb(33, 38, 52), rgb(44, 51, 69), rgb(40, 46, 62), rgb(226, 230, 240), rgb(133, 142, 164)]
    } else {
        [rgb(244, 245, 249), rgb(235, 237, 243), rgb(255, 255, 255), rgb(227, 230, 238), rgb(214, 219, 230), rgb(218, 222, 232), rgb(36, 40, 52), rgb(105, 112, 130)]
    };
    v.panel_fill = bg;
    v.window_fill = card;
    v.window_stroke = Stroke::new(1.0, line);
    v.window_corner_radius = 14.into();
    v.extreme_bg_color = side;
    v.faint_bg_color = card;
    v.weak_text_color = Some(weak);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke.color = Color32::WHITE;
    for (w, fill, fg) in [
        (&mut v.widgets.noninteractive, card, text),
        (&mut v.widgets.inactive, button, text),
        (&mut v.widgets.hovered, hover, text),
        (&mut v.widgets.active, hover, text),
        (&mut v.widgets.open, hover, text),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, line);
        w.fg_stroke.color = fg;
        w.corner_radius = 8.into();
        w.expansion = 0.0;
    }
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.6));
    ctx.set_visuals(v);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 24.0;
    });
}

/// A rounded panel that groups related controls.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let visuals = ui.visuals();
    let frame = egui::Frame::new()
        .fill(visuals.faint_bg_color)
        .stroke(visuals.widgets.noninteractive.bg_stroke)
        .corner_radius(14.0)
        .inner_margin(16.0);
    let out = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !title.is_empty() {
            ui.label(egui::RichText::new(title).size(15.0).strong());
            ui.add_space(4.0);
        }
        add(ui)
    });
    ui.add_space(4.0);
    out.inner
}

/// The one button on a screen you are most likely to press.
pub fn primary_button(ui: &mut Ui, enabled: bool, text: &str, color: Color32, size: Vec2) -> Response {
    // Greyed out it looks like any other button, so the label stays readable.
    let button = if enabled {
        egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(color)
    } else {
        egui::Button::new(text)
    }
    .min_size(size);
    ui.add_enabled(enabled, button)
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let off = ui.visuals().widgets.hovered.bg_fill;
    let fill = off.lerp_to_gamma(ACCENT, t);
    ui.painter().rect_filled(rect, 11.0, fill);
    let x = rect.left() + 11.0 + t * (rect.width() - 22.0);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy)]
pub enum Icon {
    Clock,
    Timer,
    Pomodoro,
    Stopwatch,
    Stats,
    Ripples,
    Settings,
}

/// Small line icons drawn in code, about 16 px across.
fn icon(painter: &egui::Painter, c: egui::Pos2, which: Icon, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let p = |x: f32, y: f32| c + vec2(x, y);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
    };
    match which {
        Icon::Clock => {
            painter.circle_stroke(c, 7.0, stroke);
            line((0.0, -4.0), (0.0, 0.0));
            line((0.0, 0.0), (3.0, 2.0));
        }
        Icon::Timer => {
            line((-5.0, -7.0), (5.0, -7.0));
            line((-5.0, 7.0), (5.0, 7.0));
            line((-4.0, -7.0), (4.0, 7.0));
            line((4.0, -7.0), (-4.0, 7.0));
        }
        Icon::Pomodoro => {
            painter.circle_stroke(p(0.0, 1.0), 6.5, stroke);
            line((0.0, -5.5), (0.0, -8.0));
            line((0.0, -5.5), (3.5, -7.5));
        }
        Icon::Stopwatch => {
            painter.circle_stroke(p(0.0, 1.0), 6.5, stroke);
            line((-2.0, -8.0), (2.0, -8.0));
            line((0.0, -8.0), (0.0, -5.5));
            line((0.0, 1.0), (3.0, -2.0));
        }
        Icon::Stats => {
            for (x, top) in [(-5.0, 1.0), (0.0, -6.0), (5.0, -2.0)] {
                painter.line_segment([p(x, 6.0), p(x, top)], Stroke::new(2.6, color));
            }
        }
        Icon::Ripples => {
            painter.circle_filled(c, 1.8, color);
            painter.circle_stroke(c, 4.5, stroke);
            painter.circle_stroke(c, 7.5, Stroke::new(1.0, color));
        }
        Icon::Settings => {
            painter.circle_stroke(c, 4.5, stroke);
            for i in 0..8 {
                let a = TAU * i as f32 / 8.0;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * 4.5, c + dir * 7.5], Stroke::new(2.2, color));
            }
        }
    }
}

/// A sidebar entry with an icon. `dot` marks something running there.
pub fn nav_item(ui: &mut Ui, which: Icon, name: &str, selected: bool, dot: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, name));
    let visuals = ui.visuals();
    let painter = ui.painter();
    let color = if selected {
        painter.rect_filled(rect, 9.0, ACCENT.gamma_multiply(0.18));
        painter.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 9.0), vec2(3.0, 16.0)), 2.0, ACCENT);
        visuals.strong_text_color()
    } else {
        if resp.hovered() {
            painter.rect_filled(rect, 9.0, visuals.widgets.inactive.bg_fill);
        }
        if resp.hovered() { visuals.text_color() } else { visuals.weak_text_color() }
    };
    let tint = if selected { ACCENT } else { color };
    icon(painter, rect.left_center() + vec2(21.0, 0.0), which, tint);
    painter.text(rect.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(14.0), color);
    if let Some(dot) = dot {
        painter.circle_filled(rect.right_center() - vec2(12.0, 0.0), 4.0, dot);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// The id under which this frame's progress ring leaves its place, so the
/// ripples can wrap around it.
pub fn ring_anchor() -> egui::Id {
    egui::Id::unique("ring_anchor")
}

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
    let stroke_w = 9.0;
    let r = diameter / 2.0 - stroke_w;
    ui.ctx().data_mut(|d| d.insert_temp(ring_anchor(), (c, r + stroke_w)));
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
