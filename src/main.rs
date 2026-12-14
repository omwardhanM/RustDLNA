#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod dlna;
mod gui;
mod http;
mod instance;
mod library;
mod state;

use crate::config::AppConfig;
use crate::dlna::DlnaManager;
use crate::gui::RustDlnaApp;
use crate::http::APP_ICON_PNG;
use crate::instance::SingleInstance;
use crate::state::Telemetry;
use eframe::egui;
use std::sync::Arc;

fn is_version_flag(arg: &str) -> bool {
    matches!(arg, "--version" | "-V" | "-v")
}

fn is_help_flag(arg: &str) -> bool {
    matches!(arg, "--help" | "-h")
}

fn print_help() {
    println!(
        "RustDLNA {} - Lightweight, portable DLNA Media Server\n\n\
         Usage: rustdlna [OPTIONS]\n\n\
         Options:\n  \
           -h, --help         Show this help message and exit\n  \
           -v, -V, --version  Print version information and exit\n\n\
         Portable mode:\n  \
           Place a rustdlna.json file (e.g. {{}}) next to the binary or .AppImage\n  \
           to keep configuration alongside the executable.",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| is_help_flag(arg)) {
        print_help();
        return Ok(());
    }
    if args.iter().any(|arg| is_version_flag(arg)) {
        println!("RustDLNA {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let telemetry = Telemetry::new();
    let Some(single_instance) = SingleInstance::acquire(telemetry.clone()) else {
        return Ok(());
    };

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .build()
            .expect("failed to start Tokio runtime"),
    );

    let (config, config_path) = AppConfig::load_or_default();
    let dlna = DlnaManager::new(runtime, telemetry);

    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("io.github.omwardhanm.rustdlna")
        .with_decorations(false)
        .with_inner_size([580.0, 620.0])
        .with_min_inner_size([480.0, 460.0]);

    #[cfg(target_os = "linux")]
    {
        viewport = viewport.with_transparent(true);
    }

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
        Box::new(move |cc| {
            Ok(Box::new(RustDlnaApp::new(
                cc,
                config,
                config_path,
                dlna,
                single_instance,
            )))
        }),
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

#[cfg(test)]
mod tests {
    use super::{is_help_flag, is_version_flag};

    #[test]
    fn recognizes_cli_flags() {
        assert!(is_version_flag("--version"));
        assert!(is_version_flag("-V"));
        assert!(is_version_flag("-v"));
        assert!(!is_version_flag("--verbose"));
        assert!(!is_version_flag("/media"));

        assert!(is_help_flag("--help"));
        assert!(is_help_flag("-h"));
        assert!(!is_help_flag("--headless"));
    }
}
