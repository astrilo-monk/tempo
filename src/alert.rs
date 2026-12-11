/// Plays a short three-tone chime. Windows only; elsewhere it is a no-op.
pub fn chime() {
    #[cfg(windows)]
    std::thread::spawn(|| {
        use windows_sys::Win32::System::Diagnostics::Debug::Beep;
        for freq in [784u32, 988, 1175] {
            unsafe {
                Beep(freq, 160);
            }
        }
    });
}

/// Flashes the taskbar button so a finished timer is noticed.
pub fn attention(ctx: &eframe::egui::Context) {
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestUserAttention(
        eframe::egui::UserAttentionType::Informational,
    ));
}
