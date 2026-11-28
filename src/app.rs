// src/app.rs
use crate::db::models::MediaItem;
use crate::db::mongo::MongoClient;
use crate::db::supabase::SupabaseClientWrapper;
use crate::media::{descargar_audio, AudioDescargado, Reproductor};
use crate::setup::{preparar_binarios, RutasBinarios};
use crate::shared::client::{ClienteWs, EventoControl, MensajeWs};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use uuid::Uuid;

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

#[derive(PartialEq, Debug)]
enum EstadoWs {
    Desconectado,
    Conectando,
    Conectado,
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

    // Escucha compartida (WebSocket + Supabase).
    cliente_ws: Option<ClienteWs>,
    rx_ws: Option<Receiver<MensajeWs>>,
    rx_conexion_ws: Option<Receiver<Result<(ClienteWs, Receiver<MensajeWs>), String>>>,
    session_id_actual: Option<Uuid>,
    estado_ws: EstadoWs,
    session_id_input: String,  // Para pegar el ID de una sesión a la que unirse
    guest_username_input: String, // Para que el host invite a un guest por username
    rx_crear_sesion: Option<Receiver<Result<Uuid, String>>>,
    rx_invitar_guest: Option<Receiver<Result<(), String>>>,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        let reproductor = Reproductor::nuevo().ok();

        // --- Arrancar el servidor Axum en el runtime compartido ---
        // Solo se arranca una vez; si ya está en marcha (por ejemplo, porque el
        // usuario reabre la ventana sin cerrar la app), el segundo `bind` fallará.
        crate::runtime().spawn(async {
            if let Err(e) = crate::shared::server::iniciar_servidor(3000).await {
                eprintln!("Error en el servidor WebSocket: {e}");
            }
        });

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
            cliente_ws: None,
            rx_ws: None,
            rx_conexion_ws: None,
            session_id_actual: None,
            estado_ws: EstadoWs::Desconectado,
            session_id_input: String::new(),
            guest_username_input: String::new(),
            rx_crear_sesion: None,
            rx_invitar_guest: None,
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
        self.poll_ws();
        self.poll_crear_sesion();
        self.poll_invitar_guest();
        self.poll_descarga();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            // --- Indicadores de conexión ---
            ui.horizontal(|ui| {
                if self.binarios_listos {
                    ui.colored_label(egui::Color32::GREEN, "✅ Herramientas");
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Herramientas...");
                    });
                }
                ui.separator();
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

            // --- Identificación de usuario ---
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

            // --- Escucha compartida (solo si el usuario está identificado) ---
            if self.estado_usuario == EstadoUsuario::Identificado {
                ui.group(|ui| {
                    ui.heading("🎧 Escucha compartida");
                    self.ui_escucha_compartida(ui);
                });
                ui.separator();
            }

            // --- Entrada de URL y reproducción ---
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

            ui.separator();
            ui.horizontal(|ui| {
                if let Some(reproductor) = &self.reproductor {
                    match self.estado {
                        EstadoReproduccion::Reproduciendo => {
                            if ui.button("⏸ Pausar").clicked() {
                                reproductor.pausar();
                                self.estado = EstadoReproduccion::Pausado;
                                // Avisar a los participantes de la sesión
                                if self.estado_ws == EstadoWs::Conectado {
                                    self.enviar_evento_ws(EventoControl::Pause {
                                        posicion_segundos: 0.0,
                                    });
                                }
                            }
                        }
                        EstadoReproduccion::Pausado => {
                            if ui.button("▶ Reanudar").clicked() {
                                reproductor.reanudar();
                                self.estado = EstadoReproduccion::Reproduciendo;
                                if self.estado_ws == EstadoWs::Conectado {
                                    self.enviar_evento_ws(EventoControl::Play {
                                        posicion_segundos: 0.0,
                                    });
                                }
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
    /// Sub-sección de la UI para crear sesión, unirse o invitar a un guest.
    fn ui_escucha_compartida(&mut self, ui: &mut egui::Ui) {
        // --- Estado actual de la sesión ---
        match self.session_id_actual {
            Some(id) => {
                ui.horizontal(|ui| {
                    ui.label("Sesión activa:");
                    ui.monospace(id.to_string());
                });
                ui.horizontal(|ui| {
                    let texto_estado = match self.estado_ws {
                        EstadoWs::Conectado => {
                            egui::RichText::new("🔌 Conectado al WebSocket")
                                .color(egui::Color32::GREEN)
                        }
                        EstadoWs::Conectando => {
                            egui::RichText::new("⏳ Conectando al WebSocket...")
                                .color(egui::Color32::YELLOW)
                        }
                        EstadoWs::Desconectado => {
                            egui::RichText::new("⚪ Desconectado").color(egui::Color32::GRAY)
                        }
                    };
                    ui.label(texto_estado);

                    if self.estado_ws != EstadoWs::Desconectado
                        && ui.button("Desconectar").clicked()
                    {
                        self.desconectar_ws();
                    }
                });

                // --- Solo el host puede invitar a un guest (políticas RLS) ---
                ui.horizontal(|ui| {
                    ui.label("Invitar guest (username):");
                    ui.text_edit_singleline(&mut self.guest_username_input);
                    let puede_invitar = !self.guest_username_input.trim().is_empty()
                        && self.rx_invitar_guest.is_none();
                    if ui
                        .add_enabled(puede_invitar, egui::Button::new("Invitar"))
                        .clicked()
                    {
                        self.invitar_guest();
                    }
                });
            }
            None => {
                // --- Sin sesión: crear o unirse ---
                ui.horizontal(|ui| {
                    if ui.button("🎬 Crear sesión como host").clicked() {
                        self.crear_sesion();
                    }
                    if self.rx_crear_sesion.is_some() {
                        ui.spinner();
                        ui.label("Creando sesión...");
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Unirse a sesión (ID):");
                    ui.text_edit_singleline(&mut self.session_id_input);
                    let puede_unirse = !self.session_id_input.trim().is_empty()
                        && Uuid::parse_str(self.session_id_input.trim()).is_ok();
                    if ui
                        .add_enabled(puede_unirse, egui::Button::new("Unirse"))
                        .clicked()
                    {
                        if let Ok(id) = Uuid::parse_str(self.session_id_input.trim()) {
                            self.conectar_al_ws(id);
                        }
                    }
                });
            }
        }
    }

    // ---------- Crear sesión (host) ----------

    fn crear_sesion(&mut self) {
        let Some(sb) = self.supabase.clone() else {
            self.mensaje_error = Some("Supabase no conectado.".into());
            return;
        };
        let Some(host_id) = self.usuario_id else {
            self.mensaje_error = Some("Debes identificarte primero.".into());
            return;
        };

        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            // `playlist_id` para la demo. En una versión completa sería el ObjectId
            // de una playlist almacenada en MongoDB.
            let playlist_id = "demo-playlist";
            let resultado = sb.crear_sesion(playlist_id, host_id).await;
            let _ = tx.send(resultado);
        });
        self.rx_crear_sesion = Some(rx);
    }

    fn poll_crear_sesion(&mut self) {
        let Some(rx) = &self.rx_crear_sesion else { return };
        let resultado = rx.try_recv();
        match resultado {
            Ok(Ok(id)) => {
                println!("🎬 Sesión creada: {id}");
                self.session_id_actual = Some(id);
                self.rx_crear_sesion = None;
                // Conectar al WebSocket automáticamente como host
                self.conectar_al_ws(id);
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error al crear sesión: {e}"));
                self.rx_crear_sesion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de creación de sesión terminó inesperadamente.".into());
                self.rx_crear_sesion = None;
            }
        }
    }

    // ---------- Unirse a una sesión (guest) ----------

    fn conectar_al_ws(&mut self, session_id: Uuid) {
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let resultado = crate::shared::client::conectar(session_id, 3000).await;
            let _ = tx.send(resultado);
        });
        self.rx_conexion_ws = Some(rx);
        self.session_id_actual = Some(session_id);
        self.estado_ws = EstadoWs::Conectando;
    }

    fn poll_conexion_ws(&mut self) {
        let Some(rx) = &self.rx_conexion_ws else { return };
        let resultado = rx.try_recv();
        match resultado {
            Ok(Ok((cliente, rx_recv))) => {
                println!("🔌 Conectado al WebSocket");
                self.cliente_ws = Some(cliente);
                self.rx_ws = Some(rx_recv);
                self.estado_ws = EstadoWs::Conectado;
                self.rx_conexion_ws = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error conectando al WebSocket: {e}"));
                self.estado_ws = EstadoWs::Desconectado;
                self.session_id_actual = None;
                self.rx_conexion_ws = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de conexión WebSocket terminó inesperadamente.".into());
                self.estado_ws = EstadoWs::Desconectado;
                self.rx_conexion_ws = None;
            }
        }
    }

    fn desconectar_ws(&mut self) {
        self.cliente_ws = None;
        self.rx_ws = None;
        self.session_id_actual = None;
        self.estado_ws = EstadoWs::Desconectado;
        println!("🔌 Desconectado del WebSocket");
    }

    // ---------- Enviar y recibir eventos ----------

    fn enviar_evento_ws(&self, evento: EventoControl) {
        let (Some(cliente), Some(sender_id)) = (&self.cliente_ws, self.usuario_id) else {
            return;
        };
        cliente.enviar(sender_id, evento);
    }

    fn poll_ws(&mut self) {
        // También revisamos si la conexión terminó de establecerse.
        self.poll_conexion_ws();

        let mut eventos_recibidos = Vec::new();
        if let Some(rx) = &self.rx_ws {
            while let Ok(msg) = rx.try_recv() {
                eventos_recibidos.push(msg);
            }
        }

        let Some(mi_id) = self.usuario_id else { return };

        for msg in eventos_recibidos {
            // Ignorar nuestros propios eventos (el broadcast los reenvía al emisor también).
            if msg.sender_id == mi_id {
                continue;
            }
            match msg.evento {
                EventoControl::Play { .. } => {
                    if let Some(rep) = &self.reproductor {
                        rep.reanudar();
                        self.estado = EstadoReproduccion::Reproduciendo;
                    }
                }
                EventoControl::Pause { .. } => {
                    if let Some(rep) = &self.reproductor {
                        rep.pausar();
                        self.estado = EstadoReproduccion::Pausado;
                    }
                }
                EventoControl::Seek { .. } => {
                    // (Opcional) Implementar seek con `Sink::try_seek`
                }
                EventoControl::TrackChange { url } => {
                    println!("🎵 Cambio de pista remoto: {url}");
                    self.url_input = url;
                    self.iniciar_descarga();
                }
            }
        }
    }

    // ---------- Invitar a un guest (solo host) ----------

    fn invitar_guest(&mut self) {
        let Some(sb) = self.supabase.clone() else { return };
        let Some(session_id) = self.session_id_actual else { return };
        let username = self.guest_username_input.trim().to_string();
        if username.is_empty() {
            return;
        }

        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let resultado = async {
                let user = sb
                    .buscar_usuario_por_username(&username)
                    .await?
                    .ok_or_else(|| format!("El usuario '{username}' no existe"))?;
                sb.asignar_guest(session_id, user.id).await
            }
            .await;
            let _ = tx.send(resultado);
        });
        self.rx_invitar_guest = Some(rx);
    }

    fn poll_invitar_guest(&mut self) {
        let Some(rx) = &self.rx_invitar_guest else { return };
        let resultado = rx.try_recv();
        match resultado {
            Ok(Ok(())) => {
                println!("✅ Guest invitado a la sesión");
                self.guest_username_input.clear();
                self.rx_invitar_guest = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error al invitar guest: {e}"));
                self.rx_invitar_guest = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.mensaje_error =
                    Some("El hilo de invitación terminó inesperadamente.".into());
                self.rx_invitar_guest = None;
            }
        }
    }

    // ---------- Identificación de usuario ----------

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
                if let Some(user) = sb.buscar_usuario_por_username(&username).await? {
                    return Ok::<Uuid, String>(user.id);
                }
                match sb.insertar_usuario(&username).await {
                    Ok(id) => Ok(id),
                    Err(_) => {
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

    // ---------- Polls existentes (sin cambios) ----------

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

                    // Notificar a la sesión compartida el cambio de pista
                    if self.estado_ws == EstadoWs::Conectado {
                        let url_actual = self.url_input.clone();
                        self.enviar_evento_ws(EventoControl::TrackChange { url: url_actual });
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