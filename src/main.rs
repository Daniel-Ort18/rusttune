use eframe::egui;

struct RustTuneApp {
    // Aquí irá el estado de tu aplicación (playlist, canción actual, etc.)
    url_input: String,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        Self {
            url_input: String::new(),
        }
    }
}

impl eframe::App for RustTuneApp {
    // En eframe >= 0.34, el método se llama `ui` y recibe un `&mut egui::Ui`
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("URL del video/audio:");
                ui.text_edit_singleline(&mut self.url_input);
            });

            if ui.button("Cargar y Reproducir").clicked() {
                // Aquí irá la lógica para llamar a yt-dlp
                println!("Cargando: {}", self.url_input);
            }
        });
    }
}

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