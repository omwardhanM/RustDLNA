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
        .with_decorations(false)
        .with_inner_size([580.0, 620.0])
        .with_min_inner_size([480.0, 460.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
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
