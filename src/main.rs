#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod dlna;
mod gui;
mod http;
mod library;
mod state;

use crate::config::AppConfig;
use crate::dlna::DlnaManager;
use crate::gui::RustDlnaApp;
use crate::http::APP_ICON_PNG;
use crate::state::Telemetry;
use eframe::egui;
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .build()
            .expect("failed to start Tokio runtime"),
    );

    let (config, config_path) = AppConfig::load_or_default();
    let telemetry = Telemetry::new();
    let dlna = DlnaManager::new(runtime, telemetry);

    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("rustdlna")
        .with_decorations(false)
        .with_inner_size([580.0, 620.0])
        .with_min_inner_size([480.0, 460.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    // Prefer X11/XWayland on Linux when DISPLAY is available because winit 0.30's
    // Wayland backend lacks wl_data_device drag-and-drop and window hide/show.
    #[cfg(target_os = "linux")]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = Some(Box::new(|builder| {
        let user_forced = std::env::var_os("WINIT_UNIX_BACKEND").is_some_and(|v| !v.is_empty());
        let has_x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        if !user_forced && has_x11 {
            use winit::platform::x11::EventLoopBuilderExtX11 as _;
            builder.with_x11();
        }
    }));

    let options = eframe::NativeOptions {
        viewport,
        #[cfg(target_os = "linux")]
        event_loop_builder,
        ..Default::default()
    };

    eframe::run_native(
        "RustDLNA",
        options,
        Box::new(move |cc| Ok(Box::new(RustDlnaApp::new(cc, config, config_path, dlna)))),
    )
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}
