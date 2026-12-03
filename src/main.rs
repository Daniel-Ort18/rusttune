#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// ===== Inicio y configuración global =====
mod app;
mod db;
mod media;
mod setup;
mod shared;

use app::RustTuneApp;
use eframe::egui;
use std::sync::OnceLock;

/// Conserva el runtime de Tokio para mantener activas las tareas asíncronas.
static TOKIO_RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn runtime() -> &'static tokio::runtime::Runtime {
    TOKIO_RUNTIME.get_or_init(|| {
        tokio::runtime::Runtime::new().expect("No se pudo crear el runtime de Tokio")
    })
}

// ===== Arranque de la interfaz =====
fn main() -> eframe::Result<()> {
    // Carga configuración del usuario o del entorno de desarrollo.
    let error_configuracion = setup::cargar_configuracion().err();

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
        Box::new(move |cc| {
            Ok(Box::new(RustTuneApp::new(
                &cc.egui_ctx,
                error_configuracion,
            )))
        }),
    )
}
