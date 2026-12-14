use crate::http::APP_ICON_PNG;
use crate::state::Telemetry;
use std::sync::{Arc, mpsc};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleWindow,
    ToggleServer,
    Rescan,
    Quit,
}

pub struct TrayController {
    tray_icon: Option<TrayIcon>,
    status_item: MenuItem,
    toggle_win_item: MenuItem,
    toggle_srv_item: MenuItem,
    icon_running: Option<Icon>,
    icon_stopped: Option<Icon>,
    last_srv_state: Option<(bool, u16)>,
    last_win_state: Option<(bool, bool)>,
    rx: mpsc::Receiver<TrayAction>,
}

impl TrayController {
    pub fn init_with_telemetry(telemetry: Arc<Telemetry>) -> Self {
        let (tx, rx) = mpsc::channel();

        let status_item = MenuItem::new("Server: Stopped", false, None);
        let toggle_win_item = MenuItem::new("Hide Window", true, None);
        let toggle_srv_item = MenuItem::new("Start Server", true, None);
        let rescan_item = MenuItem::new("Refresh Library", true, None);
        let quit_item = MenuItem::new("Quit RustDLNA", true, None);

        let id_win = toggle_win_item.id().clone();
        let id_srv = toggle_srv_item.id().clone();
        let id_rescan = rescan_item.id().clone();
        let id_quit = quit_item.id().clone();

        let menu = Menu::new();
        let _ = menu.append(&status_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&toggle_win_item);
        let _ = menu.append(&toggle_srv_item);
        let _ = menu.append(&rescan_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);

        let icon_running = load_tray_icon_with_badge(true).ok();
        let icon_stopped = load_tray_icon_with_badge(false).ok();

        let tray_icon = match icon_stopped.clone() {
            Some(icon) => {
                match TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_tooltip("RustDLNA — Stopped")
                    .with_icon(icon)
                    .build()
                {
                    Ok(tray) => Some(tray),
                    Err(err) => {
                        telemetry.log(format!(
                            "System tray disabled (no tray host available): {err}"
                        ));
                        None
                    }
                }
            }
            None => {
                telemetry.log("Could not decode tray icon.");
                None
            }
        };

        if tray_icon.is_some() {
            std::thread::spawn(move || {
                dispatch_menu_events(id_win, id_srv, id_rescan, id_quit, tx, telemetry);
            });
        }

        Self {
            tray_icon,
            status_item,
            toggle_win_item,
            toggle_srv_item,
            icon_running,
            icon_stopped,
            last_srv_state: None,
            last_win_state: None,
            rx,
        }
    }

    pub fn is_available(&self) -> bool {
        self.tray_icon.is_some()
    }

    pub fn shutdown(&mut self) {
        self.tray_icon = None;
    }

    pub fn try_recv(&self) -> Option<TrayAction> {
        self.rx.try_recv().ok()
    }

    pub fn sync_status(
        &mut self,
        running: bool,
        port: u16,
        window_visible: bool,
        hide_supported: bool,
    ) {
        if !self.is_available() {
            return;
        }

        let next_win_state = (window_visible, hide_supported);
        if self.last_win_state != Some(next_win_state) {
            self.last_win_state = Some(next_win_state);
            let win_text = if !hide_supported {
                "Focus Window"
            } else if window_visible {
                "Hide Window"
            } else {
                "Show Window"
            };
            self.toggle_win_item.set_text(win_text);
        }

        let next_srv_state = (running, port);
        if self.last_srv_state == Some(next_srv_state) {
            return;
        }
        self.last_srv_state = Some(next_srv_state);

        let (status_text, action_text, tooltip) = if running {
            (
                format!("Server: Running (Port {port})"),
                "Stop Server",
                format!("RustDLNA — Running (Port {port})"),
            )
        } else {
            (
                "Server: Stopped".to_string(),
                "Start Server",
                "RustDLNA — Stopped".to_string(),
            )
        };

        self.status_item.set_text(status_text);
        self.toggle_srv_item.set_text(action_text);

        if let Some(ref tray) = self.tray_icon {
            let _ = tray.set_tooltip(Some(tooltip));
            let next_icon = if running {
                self.icon_running.clone()
            } else {
                self.icon_stopped.clone()
            };
            if let Some(icon) = next_icon {
                let _ = tray.set_icon(Some(icon));
            }
        }
    }
}

fn dispatch_menu_events(
    id_win: MenuId,
    id_srv: MenuId,
    id_rescan: MenuId,
    id_quit: MenuId,
    tx: mpsc::Sender<TrayAction>,
    telemetry: Arc<Telemetry>,
) {
    let receiver = MenuEvent::receiver();
    while let Ok(event) = receiver.recv() {
        let action = if event.id == id_win {
            Some(TrayAction::ToggleWindow)
        } else if event.id == id_srv {
            Some(TrayAction::ToggleServer)
        } else if event.id == id_rescan {
            Some(TrayAction::Rescan)
        } else if event.id == id_quit {
            Some(TrayAction::Quit)
        } else {
            None
        };

        if let Some(act) = action {
            if tx.send(act).is_err() {
                break;
            }
            telemetry.request_repaint();
        }
    }
}

fn load_tray_icon_with_badge(running: bool) -> Result<Icon, String> {
    let mut img = image::load_from_memory(APP_ICON_PNG)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (w, h) = img.dimensions();

    // Paint a crisp status dot in the bottom-right corner so server state is visible at a glance.
    let radius = (w as f32 * 0.16).max(4.0);
    let border_radius = radius + 2.0;
    let cx = w as f32 - border_radius - 1.0;
    let cy = h as f32 - border_radius - 1.0;
    let dot_rgb = if running {
        [0x10_u8, 0xb9, 0x81] // emerald green
    } else {
        [0x6b_u8, 0x72, 0x80] // muted gray
    };
    let ring_rgb = [0x11_u8, 0x13, 0x18];

    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= radius {
                img.put_pixel(x, y, image::Rgba([dot_rgb[0], dot_rgb[1], dot_rgb[2], 255]));
            } else if dist <= border_radius {
                img.put_pixel(
                    x,
                    y,
                    image::Rgba([ring_rgb[0], ring_rgb[1], ring_rgb[2], 255]),
                );
            }
        }
    }

    Icon::from_rgba(img.into_raw(), w, h).map_err(|e| e.to_string())
}
