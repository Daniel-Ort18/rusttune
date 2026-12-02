// src/main.rs
mod app;
mod db;
mod media;
mod setup;
mod shared;

use app::RustTuneApp;
use eframe::egui;
use std::sync::OnceLock;

/// Runtime global de Tokio. Se crea una sola vez y vive hasta que la app se cierra.
/// Esto es crucial para que el driver de MongoDB mantenga vivas sus tareas en
/// segundo plano (monitoreo del clúster, pool de conexiones, etc.).
static TOKIO_RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn runtime() -> &'static tokio::runtime::Runtime {
    TOKIO_RUNTIME.get_or_init(|| {
        tokio::runtime::Runtime::new().expect("No se pudo crear el runtime de Tokio")
    })
}

fn main() -> eframe::Result<()> {
    // Cargar variables del archivo .env antes de cualquier otra cosa.
    dotenv::dotenv().ok();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([306.0 * 1.3, 118.0 * 1.3])
            .with_min_inner_size([236.0 * 1.3, 118.0 * 1.3])
            .with_resizable(true)
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "RustTune",
        options,
        Box::new(|cc| Ok(Box::new(RustTuneApp::new(&cc.egui_ctx)))),
    )
}
