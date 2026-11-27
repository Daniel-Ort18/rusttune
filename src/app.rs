// src/app.rs
use crate::db::models::MediaItem;
use crate::db::mongo::MongoClient;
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

    // Setup de binarios (yt-dlp + ffmpeg).
    binarios_listos: bool,
    rx_setup: Option<Receiver<Result<RutasBinarios, String>>>,
    binarios: Option<RutasBinarios>,

    // Conexión a MongoDB Atlas.
    mongo_listo: bool,
    rx_mongo: Option<Receiver<Result<MongoClient, String>>>,
    mongo: Option<MongoClient>,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        let reproductor = Reproductor::nuevo().ok();

        // --- Hilo 1: preparación de binarios (yt-dlp + ffmpeg) ---
        // Usamos el runtime compartido para ejecutar la parte async.
        let (tx_setup, rx_setup) = mpsc::channel();
        thread::spawn(move || {
            let resultado = crate::runtime().block_on(preparar_binarios());
            let _ = tx_setup.send(resultado);
        });

        // --- Hilo 2: conexión a MongoDB Atlas ---
        // Importante: también usa el runtime compartido. Si usara un runtime
        // efímero, el driver perdería sus tareas en segundo plano al terminarlo.
        let (tx_mongo, rx_mongo) = mpsc::channel();
        thread::spawn(move || {
            let resultado = crate::runtime().block_on(async {
                let uri = std::env::var("MONGODB_URI")
                    .map_err(|_| "Falta la variable MONGODB_URI en .env".to_string())?;
                MongoClient::conectar(&uri).await
            });
            let _ = tx_mongo.send(resultado);
        });

        Self {
            url_input: String::new(),
            estado: EstadoReproduccion::Inactivo,
            reproductor,
            rx_descarga: None,
            mensaje_error: None,
            binarios_listos: false,
            rx_setup: Some(rx_setup),
            binarios: None,
            mongo_listo: false,
            rx_mongo: Some(rx_mongo),
            mongo: None,
        }
    }
}

impl eframe::App for RustTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Revisamos los canales antes de dibujar la UI para no bloquearla.
        self.poll_setup();
        self.poll_mongo();
        self.poll_descarga();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            // --- Estado de las conexiones en segundo plano ---
            ui.horizontal(|ui| {
                if self.binarios_listos {
                    ui.colored_label(egui::Color32::GREEN, "✅ Herramientas listas");
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparando herramientas...");
                    });
                }
                ui.separator();
                if self.mongo_listo {
                    ui.colored_label(egui::Color32::GREEN, "✅ MongoDB conectado");
                } else if self.rx_mongo.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Conectando a MongoDB...");
                    });
                } else {
                    ui.colored_label(egui::Color32::YELLOW, "⚠ MongoDB no conectado");
                }
            });
            ui.separator();

            // --- Entrada de URL ---
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.text_edit_singleline(&mut self.url_input);
            });

            // --- Botón de carga ---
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

            // --- Estado de descarga ---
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
        let resultado = rx.try_recv();
        match resultado {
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

    fn poll_mongo(&mut self) {
        let Some(rx) = &self.rx_mongo else { return };
        let resultado = rx.try_recv();
        match resultado {
            Ok(Ok(cliente)) => {
                println!("✅ Conectado a MongoDB Atlas");
                self.mongo = Some(cliente);
                self.mongo_listo = true;
                self.rx_mongo = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error conectando a MongoDB: {e}"));
                self.rx_mongo = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de conexión a MongoDB terminó inesperadamente.".into());
                self.rx_mongo = None;
            }
        }
    }

    fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok(audio)) => {
                    // 1. Reproducir el audio.
                    if let Some(reproductor) = &self.reproductor {
                        match reproductor.reproducir(&audio.bytes) {
                            Ok(_) => {
                                self.estado = EstadoReproduccion::Reproduciendo;
                                println!("🎵 Reproduciendo: {}", audio.titulo);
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

                    // 2. Insertar metadatos en MongoDB usando el runtime compartido.
                    if let Some(mongo) = self.mongo.clone() {
                        let url_original = self.url_input.clone();
                        let titulo = audio.titulo.clone();
                        let duracion = audio.duracion_segundos;

                        crate::runtime().spawn(async move {
                            let item = MediaItem {
                                id: None,
                                titulo: titulo.clone(),
                                url_original,
                                duracion_segundos: duracion,
                                fuente: "youtube".to_string(),
                            };
                            match mongo.insertar_media(item).await {
                                Ok(id) => println!(
                                    "📥 Metadatos guardados en MongoDB (id: {id}) para: {titulo}"
                                ),
                                Err(e) => {
                                    eprintln!("Error al guardar metadatos en MongoDB: {e}")
                                }
                            }
                        });
                    } else {
                        println!("⚠ MongoDB no conectado; no se guardaron los metadatos.");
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
            if self.estado == EstadoReproduccion::Reproduciendo && reproductor.esta_vacio() {
                self.estado = EstadoReproduccion::Inactivo;
            }
        }
    }
}