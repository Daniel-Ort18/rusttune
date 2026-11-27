// src/app.rs
use crate::media::{descargar_audio, AudioDescargado, Reproductor};
use crate::setup::{preparar_binarios, RutasBinarios};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use eframe::egui;

#[derive(PartialEq, Debug)]
enum EstadoReproduccion {
    Inactivo,
    Descargando,
    Reproduciendo,
    Pausado,
}

pub struct RustTuneApp {
    url_input: String,
    estado: EstadoReproduccion,
    reproductor: Option<Reproductor>,
    rx_descarga: Option<Receiver<Result<AudioDescargado, String>>>,
    mensaje_error: Option<String>,

    // Estado del setup (descarga inicial de yt-dlp y ffmpeg).
    binarios_listos: bool,
    rx_setup: Option<Receiver<Result<RutasBinarios, String>>>,
    binarios: Option<RutasBinarios>,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        let reproductor = Reproductor::nuevo().ok();

        // Lanzamos la preparación de binarios en un hilo aparte desde el arranque.
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let resultado = tokio::runtime::Runtime::new()
                .map_err(|e| format!("Error al crear runtime: {e}"))
                .and_then(|rt| rt.block_on(preparar_binarios()));
            let _ = tx.send(resultado);
        });

        Self {
            url_input: String::new(),
            estado: EstadoReproduccion::Inactivo,
            reproductor,
            rx_descarga: None,
            mensaje_error: None,
            binarios_listos: false,
            rx_setup: Some(rx),
            binarios: None,
        }
    }
}

impl eframe::App for RustTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Primero revisamos si hay novedades de los hilos en segundo plano.
        self.poll_setup();
        self.poll_descarga();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            // --- Estado de preparación de herramientas ---
            if !self.binarios_listos {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Preparando herramientas (yt-dlp y ffmpeg)...");
                });
            }

            // --- Entrada de URL ---
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.text_edit_singleline(&mut self.url_input);
            });

            // --- Botón de carga (deshabilitado hasta que los binarios estén listos) ---
            let puede_cargar = self.binarios_listos
                && matches!(self.estado, EstadoReproduccion::Inactivo)
                && !self.url_input.trim().is_empty();

            if ui
                .add_enabled(puede_cargar, egui::Button::new("Cargar y Reproducir"))
                .clicked()
            {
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

            // --- Estado de descarga en curso ---
            if self.estado == EstadoReproduccion::Descargando {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Descargando audio...");
                });
            }

            // --- Mensajes de error ---
            if let Some(error) = &self.mensaje_error {
                ui.colored_label(egui::Color32::RED, format!("Error: {error}"));
            }
        });
    }
}

impl RustTuneApp {
    fn iniciar_descarga(&mut self) {
        let url = self.url_input.clone();
        let binarios = match &self.binarios {
            Some(b) => b.clone(),
            None => {
                self.mensaje_error = Some("Los binarios aún no están listos.".into());
                return;
            }
        };

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let resultado = descargar_audio(&url, &binarios);
            let _ = tx.send(resultado);
        });

        self.rx_descarga = Some(rx);
        self.estado = EstadoReproduccion::Descargando;
        self.mensaje_error = None;
    }

    fn poll_setup(&mut self) {
        let Some(rx) = &self.rx_setup else { return };

        match rx.try_recv() {
            Ok(Ok(rutas)) => {
                self.binarios = Some(rutas);
                self.binarios_listos = true;
                self.rx_setup = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error preparando binarios: {e}"));
                self.rx_setup = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de preparación terminó inesperadamente.".into());
                self.rx_setup = None;
            }
        }
    }

    fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok(audio)) => {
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
                        self.mensaje_error =
                            Some("No hay dispositivo de audio disponible.".into());
                        self.estado = EstadoReproduccion::Inactivo;
                    }
                    self.rx_descarga = None;
                }
                Ok(Err(e)) => {
                    self.mensaje_error = Some(e);
                    self.estado = EstadoReproduccion::Inactivo;
                    self.rx_descarga = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.mensaje_error =
                        Some("El hilo de descarga terminó inesperadamente.".into());
                    self.estado = EstadoReproduccion::Inactivo;
                    self.rx_descarga = None;
                }
            }
        }

        // Si el reproductor terminó la canción por sí solo, volvemos a "Inactivo".
        if let Some(reproductor) = &self.reproductor {
            let vacio = reproductor.esta_vacio();
            if self.estado == EstadoReproduccion::Reproduciendo && vacio {
                self.estado = EstadoReproduccion::Inactivo;
            }
        }
    }
}