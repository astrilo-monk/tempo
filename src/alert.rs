/// Flashes the taskbar button so a finished timer is noticed.
pub fn attention(ctx: &eframe::egui::Context) {
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestUserAttention(
        eframe::egui::UserAttentionType::Informational,
    ));
}
