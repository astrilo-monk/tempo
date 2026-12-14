//! The system tray icon (Windows). Tempo keeps running here when you close
//! the window. On other systems there is no tray, and closing the window just
//! asks before quitting a running timer. Set TEMPO_FAKE_TRAY=1 to pretend a
//! tray exists, which is how the hide-and-restore flow is tested without one.

use crate::glance::Glance;
use eframe::egui;
use std::sync::{Arc, Mutex};

/// Something the tray (or a shortcut, or the mini timer) asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    ShowWindow,
    ToggleWindow,
    ToggleRun,
    StopRun,
    ToggleMini,
    Quit,
}

type Queue = Arc<Mutex<Vec<Command>>>;

pub struct Tray {
    queue: Queue,
    fake: bool,
    #[cfg(windows)]
    win: Option<win::Inner>,
    /// What the tray last showed, to avoid redundant updates.
    shown: Option<String>,
}

impl Tray {
    /// Create on the thread that runs the window's event loop.
    pub fn new(ctx: &egui::Context) -> Self {
        let queue: Queue = Arc::default();
        let fake = std::env::var_os("TEMPO_FAKE_TRAY").is_some();
        let _ = ctx;
        Self {
            #[cfg(windows)]
            win: win::Inner::new(ctx, queue.clone()),
            queue,
            fake,
            shown: None,
        }
    }

    /// Whether there is a tray icon to bring the window back from.
    pub fn available(&self) -> bool {
        #[cfg(windows)]
        if self.win.is_some() {
            return true;
        }
        self.fake
    }

    /// Commands from the tray menu since the last call.
    pub fn poll(&self) -> Vec<Command> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Keeps the tooltip and the Pause/Resume item in step with what is running.
    pub fn update(&mut self, glance: Option<&Glance>) {
        let tip = match glance {
            Some(g) => format!("Tempo - {}", g.summary()),
            None => "Tempo".to_string(),
        };
        let key = format!("{tip}|{}", glance.map(|g| g.running).unwrap_or(false));
        if self.shown.as_deref() == Some(&key) {
            return;
        }
        self.shown = Some(key);
        #[cfg(windows)]
        if let Some(w) = &self.win {
            w.update(&crate::glance::clip(&tip, 120), glance);
        }
    }
}

#[cfg(windows)]
mod win {
    use super::{Command, Queue};
    use crate::glance::Glance;
    use eframe::egui;
    use std::sync::Arc;
    use tray_icon::menu::{Menu, MenuEvent, MenuEventHandler, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Inner {
        tray: TrayIcon,
        run: MenuItem,
    }

    impl Inner {
        pub fn new(ctx: &egui::Context, queue: Queue) -> Option<Self> {
            let icon = crate::app_icon();
            let icon = Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()?;

            let show = MenuItem::with_id("show", "Show Tempo", true, None);
            let run = MenuItem::with_id("run", "Start / pause", false, None);
            let mini = MenuItem::with_id("mini", "Mini timer", true, None);
            let quit = MenuItem::with_id("quit", "Quit Tempo", true, None);
            let menu = Menu::new();
            menu.append(&show).ok()?;
            menu.append(&run).ok()?;
            menu.append(&mini).ok()?;
            menu.append(&PredefinedMenuItem::separator()).ok()?;
            menu.append(&quit).ok()?;

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip("Tempo")
                .with_icon(icon)
                .build()
                .ok()?;

            // Both handlers run on the window thread. They queue the command and
            // wake the app, which may be asleep behind a hidden window.
            let (q, c) = (queue.clone(), ctx.clone());
            let handler: MenuEventHandler = Arc::new(move |e: MenuEvent| {
                let id: &MenuId = e.id();
                let cmd = match id.0.as_str() {
                    "show" => Command::ShowWindow,
                    "run" => Command::ToggleRun,
                    "mini" => Command::ToggleMini,
                    "quit" => Command::Quit,
                    _ => return,
                };
                if let Ok(mut q) = q.lock() {
                    q.push(cmd);
                }
                c.request_repaint();
            });
            MenuEvent::set_event_handler(Some(handler));

            let (q, c) = (queue, ctx.clone());
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                let click = match e {
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => true,
                    TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => true,
                    _ => false,
                };
                if click {
                    if let Ok(mut q) = q.lock() {
                        // A double click sends a click first; showing twice is harmless.
                        q.push(Command::ShowWindow);
                    }
                    c.request_repaint();
                }
            }));

            Some(Self { tray, run })
        }

        pub fn update(&self, tooltip: &str, glance: Option<&Glance>) {
            let _ = self.tray.set_tooltip(Some(tooltip));
            match glance {
                Some(g) => {
                    self.run.set_text(if g.running { "Pause" } else { "Resume" });
                    self.run.set_enabled(true);
                }
                None => {
                    self.run.set_text("Start / pause");
                    self.run.set_enabled(false);
                }
            }
        }
    }
}
