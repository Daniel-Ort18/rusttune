// src/app.rs (o main.rs)
use eframe::egui;
use crate::media::{descargar_audio, AudioDescargado, Reproductor};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

pub struct RustTuneApp {
    url_input: String,
    estado: EstadoReproduccion,
    reproductor: Option<Reproductor>,
    rx_descarga: Option<Receiver<Result<AudioDescargado, String>>>,
    mensaje_error: Option<String>,
}

#[derive(PartialEq, Debug)]
enum EstadoReproduccion {
    Inactivo,
    Descargando,
    Reproduciendo,
    Pausado,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        // Intentamos crear el reproductor al inicio. Si falla, la app puede seguir sin audio.
        let reproductor = Reproductor::nuevo().ok();
        Self {
            url_input: String::new(),
            estado: EstadoReproduccion::Inactivo,
            reproductor,
            rx_descarga: None,
            mensaje_error: None,
        }
    }
}

impl eframe::App for RustTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            // --- Sección de entrada de URL ---
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.text_edit_singleline(&mut self.url_input);
            });

            // --- Botón de carga ---
            let puede_cargar = matches!(self.estado, EstadoReproduccion::Inactivo)
                && !self.url_input.trim().is_empty();

            if ui.add_enabled(puede_cargar, egui::Button::new("Cargar y Reproducir")).clicked() {
                self.iniciar_descarga();
            }

            // --- Controles de reproducción ---
            ui.separator();
            ui.horizontal(|ui| {
                if let Some(reproductor) = &self.reproductor {
                    match self.estado {
                        EstadoReproduccion::Reproduciendo => {
                            if ui.button("⏸ Pausar").clicked() {
                                reproductor.pausar();
                                self.estado = EstadoReproduccion::Pausado;
                            }
                        }
                        EstadoReproduccion::Pausado => {
                            if ui.button("▶ Reanudar").clicked() {
                                reproductor.reanudar();
                                self.estado = EstadoReproduccion::Reproduciendo;
                            }
                        }
                        _ => {}
                    }

                    if ui.button("⏹ Detener").clicked() {
                        reproductor.detener();
                        self.estado = EstadoReproduccion::Inactivo;
                    }
                }
            });

            // --- Mostrar estado y errores ---
            match self.estado {
                EstadoReproduccion::Descargando => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Descargando audio...");
                    });
                }
                _ => {}
            }

            if let Some(error) = &self.mensaje_error {
                ui.colored_label(egui::Color32::RED, format!("Error: {error}"));
            }

            // --- Comprobar si la descarga en segundo plano ha terminado ---
            self.poll_descarga();
        });
    }
}

impl RustTuneApp {
    fn iniciar_descarga(&mut self) {
        let url = self.url_input.clone();
        let (tx, rx) = mpsc::channel();

        // Lanzamos la descarga en un hilo separado para no bloquear la UI.
        thread::spawn(move || {
            let resultado = descargar_audio(&url);
            let _ = tx.send(resultado);
        });

        self.rx_descarga = Some(rx);
        self.estado = EstadoReproduccion::Descargando;
        self.mensaje_error = None;
    }

    fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok(audio)) => {
                    // La descarga fue exitosa. Intentamos reproducir.
                    if let Some(reproductor) = &self.reproductor {
                        match reproductor.reproducir(&audio.bytes) {
                            Ok(_) => {
                                self.estado = EstadoReproduccion::Reproduciendo;
                                println!("Reproduciendo: {}", audio.titulo);
                            }
                            Err(e) => {
                                self.mensaje_error = Some(e);
                                self.estado = EstadoReproduccion::Inactivo;
                            }
                        }
                    } else {
                        self.mensaje_error = Some("No hay dispositivo de audio disponible.".into());
                        self.estado = EstadoReproduccion::Inactivo;
                    }
                    self.rx_descarga = None;
                }
                Ok(Err(e)) => {
                    self.mensaje_error = Some(e);
                    self.estado = EstadoReproduccion::Inactivo;
                    self.rx_descarga = None;
                }
                Err(TryRecvError::Empty) => {
                    // La descarga sigue en curso. No hacemos nada.
                }
                Err(TryRecvError::Disconnected) => {
                    self.mensaje_error = Some("El hilo de descarga terminó inesperadamente.".into());
                    self.estado = EstadoReproduccion::Inactivo;
                    self.rx_descarga = None;
                }
            }
        }

        // Si el sink se vació por sí solo (la canción terminó), actualizamos el estado.
        if let Some(reproductor) = &self.reproductor {
            if self.estado == EstadoReproduccion::Reproduciendo && reproductor.esta_vacio() {
                self.estado = EstadoReproduccion::Inactivo;
            }
        }
    }
}