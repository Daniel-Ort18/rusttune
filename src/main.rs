// src/main.rs
mod app;
mod media;

use app::RustTuneApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([800.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "RustTune",
        options,
        Box::new(|_cc| Ok(Box::<RustTuneApp>::default())),
    )
}