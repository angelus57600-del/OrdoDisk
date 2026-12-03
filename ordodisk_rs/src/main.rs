#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod classifier;
mod model;
mod ops;
mod safety;
mod scanner;

use app::OrdoDiskApp;
use eframe::egui;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1260.0, 790.0])
        .with_min_inner_size([1020.0, 660.0])
        .with_title("OrdoDisk — Organisateur intelligent de disque");

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "OrdoDisk",
        options,
        Box::new(|cc| Ok(Box::new(OrdoDiskApp::new(cc)))),
    )
}
