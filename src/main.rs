#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod brain;
mod character;
mod context;
mod math_eval;
mod storage;
mod updater;

use app::ClippyApp;
use character::generate_window_icon;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let icon = generate_window_icon();

    let viewport = egui::ViewportBuilder::default()
        .with_title("Personal Clippy")
        .with_inner_size([365.0, 505.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_resizable(false)
        .with_icon(std::sync::Arc::new(icon));

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Personal Clippy",
        native_options,
        Box::new(|cc| Ok(Box::new(ClippyApp::new(cc)))),
    )
}
