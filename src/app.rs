// src/app.rs
use crate::db::models::MediaItem;
use crate::db::mongo::MongoClient;
use crate::db::supabase::SupabaseClientWrapper;
use crate::media::{descargar_audio, AudioDescargado, Reproductor};
use crate::setup::{preparar_binarios, RutasBinarios};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use uuid::Uuid;
use eframe::egui;


#[derive(PartialEq, Debug)]
enum EstadoReproduccion {
    Inactivo,
    Descargando,
    Reproduciendo,
    Pausado,
}

#[derive(PartialEq, Debug)]
enum EstadoUsuario {
    SinIdentificar,
    Registrando,
    Identificado,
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

    // Conexión a Supabase.
    supabase_listo: bool,
    rx_supabase: Option<Receiver<Result<SupabaseClientWrapper, String>>>,
    supabase: Option<SupabaseClientWrapper>,

    // Identificación del usuario actual (para escucha compartida).
    username_input: String,
    usuario_id: Option<Uuid>,
    estado_usuario: EstadoUsuario,
    rx_usuario: Option<Receiver<Result<Uuid, String>>>,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        let reproductor = Reproductor::nuevo().ok();

        // --- Hilo 1: preparación de binarios ---
        let (tx_setup, rx_setup) = mpsc::channel();
        thread::spawn(move || {
            let resultado = crate::runtime().block_on(preparar_binarios());
            let _ = tx_setup.send(resultado);
        });

        // --- Hilo 2: conexión a MongoDB ---
        let (tx_mongo, rx_mongo) = mpsc::channel();
        thread::spawn(move || {
            let resultado = crate::runtime().block_on(async {
                let uri = std::env::var("MONGODB_URI")
                    .map_err(|_| "Falta la variable MONGODB_URI en .env".to_string())?;
                MongoClient::conectar(&uri).await
            });
            let _ = tx_mongo.send(resultado);
        });

        // --- Hilo 3: conexión a Supabase ---
        let (tx_supabase, rx_supabase) = mpsc::channel();
        thread::spawn(move || {
            let resultado = (|| -> Result<SupabaseClientWrapper, String> {
                let url = std::env::var("SUPABASE_URL")
                    .map_err(|_| "Falta SUPABASE_URL en .env".to_string())?;
                let key = std::env::var("SUPABASE_ANON_KEY")
                    .map_err(|_| "Falta SUPABASE_ANON_KEY en .env".to_string())?;
                SupabaseClientWrapper::conectar(&url, &key)
            })();
            let _ = tx_supabase.send(resultado);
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
            supabase_listo: false,
            rx_supabase: Some(rx_supabase),
            supabase: None,
            username_input: String::new(),
            usuario_id: None,
            estado_usuario: EstadoUsuario::SinIdentificar,
            rx_usuario: None,
        }
    }
}

impl eframe::App for RustTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Poll de todos los canales en segundo plano.
        self.poll_setup();
        self.poll_mongo();
        self.poll_supabase();
        self.poll_usuario();
        self.poll_descarga();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            // --- Indicadores de conexión ---
            ui.horizontal(|ui| {
                // Herramientas
                if self.binarios_listos {
                    ui.colored_label(egui::Color32::GREEN, "✅ Herramientas");
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Herramientas...");
                    });
                }
                ui.separator();
                // MongoDB
                if self.mongo_listo {
                    ui.colored_label(egui::Color32::GREEN, "✅ MongoDB");
                } else if self.rx_mongo.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("MongoDB...");
                    });
                } else {
                    ui.colored_label(egui::Color32::YELLOW, "⚠ MongoDB");
                }
                ui.separator();
                // Supabase
                if self.supabase_listo {
                    ui.colored_label(egui::Color32::GREEN, "✅ Supabase");
                } else if self.rx_supabase.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Supabase...");
                    });
                } else {
                    ui.colored_label(egui::Color32::YELLOW, "⚠ Supabase");
                }
            });
            ui.separator();

            // --- Identificación de usuario (para escucha compartida) ---
            if self.supabase_listo {
                match self.estado_usuario {
                    EstadoUsuario::SinIdentificar => {
                        ui.horizontal(|ui| {
                            ui.label("Tu nombre de usuario:");
                            ui.text_edit_singleline(&mut self.username_input);
                            let listo = !self.username_input.trim().is_empty();
                            if ui.add_enabled(listo, egui::Button::new("Identificarme")).clicked() {
                                self.identificarme();
                            }
                        });
                    }
                    EstadoUsuario::Registrando => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Registrando usuario...");
                        });
                    }
                    EstadoUsuario::Identificado => {
                        let id_short = self
                            .usuario_id
                            .map(|id| id.to_string().chars().take(8).collect::<String>())
                            .unwrap_or_default();
                        ui.colored_label(
                            egui::Color32::GREEN,
                            format!("👤 Conectado como: {} ({})", self.username_input, id_short),
                        );
                    }
                }
                ui.separator();
            }

            // --- Entrada de URL ---
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.text_edit_singleline(&mut self.url_input);
            });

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

            if self.estado == EstadoReproduccion::Descargando {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Descargando audio...");
                });
            }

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

    /// Inicia el flujo de identificación: buscar o crear el usuario en Supabase.
    fn identificarme(&mut self) {
        let Some(sb) = self.supabase.clone() else {
            self.mensaje_error = Some("Supabase no conectado.".into());
            return;
        };
        let username = self.username_input.trim().to_string();
        if username.is_empty() {
            return;
        }

        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let resultado = async {
                // 1. Intentar encontrar el usuario
                if let Some(user) = sb.buscar_usuario_por_username(&username).await? {
                    return Ok::<Uuid, String>(user.id);
                }
                // 2. Si no existe, crearlo
                match sb.insertar_usuario(&username).await {
                    Ok(id) => Ok(id),
                    Err(_) => {
                        // Posible race condition: alguien lo creó justo antes. Reintento.
                        if let Some(user) = sb.buscar_usuario_por_username(&username).await? {
                            Ok(user.id)
                        } else {
                            Err("No se pudo crear ni encontrar el usuario".to_string())
                        }
                    }
                }
            }
            .await;
            let _ = tx.send(resultado);
        });

        self.rx_usuario = Some(rx);
        self.estado_usuario = EstadoUsuario::Registrando;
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

    fn poll_supabase(&mut self) {
        let Some(rx) = &self.rx_supabase else { return };
        let resultado = rx.try_recv();
        match resultado {
            Ok(Ok(cliente)) => {
                println!("✅ Conectado a Supabase");
                self.supabase = Some(cliente);
                self.supabase_listo = true;
                self.rx_supabase = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error conectando a Supabase: {e}"));
                self.rx_supabase = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de conexión a Supabase terminó inesperadamente.".into());
                self.rx_supabase = None;
            }
        }
    }

    fn poll_usuario(&mut self) {
        let Some(rx) = &self.rx_usuario else { return };
        let resultado = rx.try_recv();
        match resultado {
            Ok(Ok(id)) => {
                println!("👤 Usuario identificado: {id}");
                self.usuario_id = Some(id);
                self.estado_usuario = EstadoUsuario::Identificado;
                self.rx_usuario = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error identificando usuario: {e}"));
                self.estado_usuario = EstadoUsuario::SinIdentificar;
                self.rx_usuario = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de identificación terminó inesperadamente.".into());
                self.estado_usuario = EstadoUsuario::SinIdentificar;
                self.rx_usuario = None;
            }
        }
    }

    fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok(audio)) => {
                    // 1. Reproducir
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

                    // 2. Insertar metadatos en MongoDB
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
                                    "📥 Metadatos en MongoDB (id: {id}) para: {titulo} ({}s)",
                                    duracion.map(|d| d.to_string()).unwrap_or_else(|| "?".into())
                                ),
                                Err(e) => eprintln!("Error al guardar en MongoDB: {e}"),
                            }
                        });
                    } else {
                        println!("⚠ MongoDB no conectado; no se guardaron metadatos.");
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

        if let Some(reproductor) = &self.reproductor {
            if self.estado == EstadoReproduccion::Reproduciendo && reproductor.esta_vacio() {
                self.estado = EstadoReproduccion::Inactivo;
            }
        }
    }
}