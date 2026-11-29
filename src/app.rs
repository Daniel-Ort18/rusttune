// src/app.rs
use crate::db::models::MediaItem;
use crate::db::mongo::MongoClient;
use crate::db::supabase::SupabaseClientWrapper;
use crate::media::{descargar_audio, obtener_metadatos, AudioDescargado, Reproductor};
use crate::setup::{preparar_binarios, RutasBinarios};
use crate::shared::client::{ClienteWs, EventoControl, MensajeWs};
use eframe::egui;
use mongodb::bson::oid::ObjectId;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(PartialEq, Debug, Clone, Copy)]
enum OrigenCarga {
    Local,
    Remoto,
}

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
    rx_descarga: Option<Receiver<Result<(AudioDescargado, OrigenCarga), String>>>,
    mensaje_error: Option<String>,

    // Posición de reproducción (tracking manual, no dependemos de rodio)
    posicion_base: f64,
    tiempo_inicio_play: Option<Instant>,
    pending_seek: Option<(f64, bool)>, // (segundos, debe_reproducir)

    binarios_listos: bool,
    rx_setup: Option<Receiver<Result<RutasBinarios, String>>>,
    binarios: Option<RutasBinarios>,

    mongo_listo: bool,
    rx_mongo: Option<Receiver<Result<MongoClient, String>>>,
    mongo: Option<MongoClient>,

    supabase_listo: bool,
    rx_supabase: Option<Receiver<Result<SupabaseClientWrapper, String>>>,
    supabase: Option<SupabaseClientWrapper>,

    username_input: String,
    usuario_id: Option<Uuid>,
    estado_usuario: EstadoUsuario,
    rx_usuario: Option<Receiver<Result<Uuid, String>>>,

    cliente_ws: Option<ClienteWs>,
    rx_ws: Option<Receiver<MensajeWs>>,
    rx_conexion_ws: Option<Receiver<Result<(ClienteWs, Receiver<MensajeWs>), String>>>,
    session_id_actual: Option<Uuid>,
    estado_ws: EstadoWs,
    es_host: bool,
    last_sync: Option<Instant>,
    session_id_input: String,
    guest_username_input: String,
    rx_crear_sesion: Option<Receiver<Result<Uuid, String>>>,
    rx_invitar_guest: Option<Receiver<Result<(), String>>>,

    playlists: Vec<crate::db::models::Playlist>,
    rx_playlists: Option<Receiver<Result<Vec<crate::db::models::Playlist>, String>>>,
    rx_crear_playlist: Option<Receiver<Result<ObjectId, String>>>,
    rx_agregar_a_playlist: Option<Receiver<Result<(), String>>>,
    rx_eliminar_playlist: Option<Receiver<Result<(), String>>>,
    nueva_playlist_nombre: String,
    nueva_playlist_desc: String,
    playlist_seleccionada: Option<ObjectId>,
    ultimo_media_id: Option<ObjectId>,
    rx_media_insertado: Option<Receiver<Result<ObjectId, String>>>,

    // Añadir por URL (sin reproducir)
    nueva_url_playlist: String,
    rx_agregar_por_url: Option<Receiver<Result<ObjectId, String>>>,
}

impl Default for RustTuneApp {
    fn default() -> Self {
        let reproductor = Reproductor::nuevo().ok();

        crate::runtime().spawn(async {
            if let Err(e) = crate::shared::server::iniciar_servidor(3000).await {
                eprintln!("Error en el servidor WebSocket: {e}");
            }
        });

        let (tx_setup, rx_setup) = mpsc::channel();
        thread::spawn(move || {
            let r = crate::runtime().block_on(preparar_binarios());
            let _ = tx_setup.send(r);
        });

        let (tx_mongo, rx_mongo) = mpsc::channel();
        thread::spawn(move || {
            let r = crate::runtime().block_on(async {
                let uri = std::env::var("MONGODB_URI")
                    .map_err(|_| "Falta MONGODB_URI".to_string())?;
                MongoClient::conectar(&uri).await
            });
            let _ = tx_mongo.send(r);
        });

        let (tx_sb, rx_sb) = mpsc::channel();
        thread::spawn(move || {
            let r = (|| -> Result<SupabaseClientWrapper, String> {
                let url = std::env::var("SUPABASE_URL").map_err(|_| "Falta SUPABASE_URL".to_string())?;
                let key = std::env::var("SUPABASE_ANON_KEY").map_err(|_| "Falta SUPABASE_ANON_KEY".to_string())?;
                SupabaseClientWrapper::conectar(&url, &key)
            })();
            let _ = tx_sb.send(r);
        });

        Self {
            url_input: String::new(),
            estado: EstadoReproduccion::Inactivo,
            reproductor,
            rx_descarga: None,
            mensaje_error: None,
            posicion_base: 0.0,
            tiempo_inicio_play: None,
            pending_seek: None,
            binarios_listos: false,
            rx_setup: Some(rx_setup),
            binarios: None,
            mongo_listo: false,
            rx_mongo: Some(rx_mongo),
            mongo: None,
            supabase_listo: false,
            rx_supabase: Some(rx_sb),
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
            es_host: false,
            last_sync: None,
            session_id_input: String::new(),
            guest_username_input: String::new(),
            rx_crear_sesion: None,
            rx_invitar_guest: None,
            playlists: Vec::new(),
            rx_playlists: None,
            rx_crear_playlist: None,
            rx_agregar_a_playlist: None,
            rx_eliminar_playlist: None,
            nueva_playlist_nombre: String::new(),
            nueva_playlist_desc: String::new(),
            playlist_seleccionada: None,
            ultimo_media_id: None,
            rx_media_insertado: None,
            nueva_url_playlist: String::new(),
            rx_agregar_por_url: None,
        }
    }
}

impl eframe::App for RustTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_setup();
        self.poll_mongo();
        self.poll_supabase();
        self.poll_usuario();
        self.poll_ws();
        self.poll_crear_sesion();
        self.poll_invitar_guest();
        self.poll_descarga();
        self.poll_playlists();
        self.poll_crear_playlist();
        self.poll_agregar_a_playlist();
        self.poll_eliminar_playlist();
        self.poll_media_insertado();
        self.poll_agregar_por_url();
        self.sync_periodico_host();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("🎵 RustTune");
            ui.separator();

            ui.horizontal(|ui| {
                if self.binarios_listos {
                    ui.colored_label(egui::Color32::GREEN, "✅ Herramientas");
                } else {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("Herramientas..."); });
                }
                ui.separator();
                if self.mongo_listo {
                    ui.colored_label(egui::Color32::GREEN, "✅ MongoDB");
                } else if self.rx_mongo.is_some() {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("MongoDB..."); });
                } else {
                    ui.colored_label(egui::Color32::YELLOW, "⚠ MongoDB");
                }
                ui.separator();
                if self.supabase_listo {
                    ui.colored_label(egui::Color32::GREEN, "✅ Supabase");
                } else if self.rx_supabase.is_some() {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("Supabase..."); });
                } else {
                    ui.colored_label(egui::Color32::YELLOW, "⚠ Supabase");
                }
            });
            ui.separator();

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
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Registrando usuario..."); });
                    }
                    EstadoUsuario::Identificado => {
                        let id_short = self.usuario_id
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

            if self.mongo_listo && self.estado_usuario == EstadoUsuario::Identificado {
                ui.group(|ui| {
                    ui.heading("🎼 Mis Playlists");
                    self.ui_playlists(ui);
                });
                ui.separator();
            }

            if self.estado_usuario == EstadoUsuario::Identificado && self.mongo_listo {
                ui.group(|ui| {
                    ui.heading("🎧 Escucha compartida");
                    self.ui_escucha_compartida(ui);
                });
                ui.separator();
            }

            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.text_edit_singleline(&mut self.url_input);
            });

            let puede_cargar = self.binarios_listos
                && matches!(self.estado, EstadoReproduccion::Inactivo)
                && !self.url_input.trim().is_empty();

            if ui.add_enabled(puede_cargar, egui::Button::new("Cargar y Reproducir")).clicked() {
                self.iniciar_descarga(OrigenCarga::Local);
            }

            ui.separator();
            ui.horizontal(|ui| {
                if let Some(rep) = &self.reproductor {
                    match self.estado {
                        EstadoReproduccion::Reproduciendo => {
                            if ui.button("⏸ Pausar").clicked() {
                                rep.pausar();
                                // acumular posición
                                if let Some(t) = self.tiempo_inicio_play.take() {
                                    self.posicion_base += t.elapsed().as_secs_f64();
                                }
                                self.estado = EstadoReproduccion::Pausado;
                                if self.estado_ws == EstadoWs::Conectado {
                                    self.enviar_evento_ws(EventoControl::Pause { posicion_segundos: self.posicion_actual() });
                                }
                            }
                        }
                        EstadoReproduccion::Pausado => {
                            if ui.button("▶ Reanudar").clicked() {
                                rep.reanudar();
                                self.tiempo_inicio_play = Some(Instant::now());
                                self.estado = EstadoReproduccion::Reproduciendo;
                                if self.estado_ws == EstadoWs::Conectado {
                                    self.enviar_evento_ws(EventoControl::Play { posicion_segundos: self.posicion_actual() });
                                }
                            }
                        }
                        _ => {}
                    }
                    if ui.button("⏹ Detener").clicked() {
                        rep.detener();
                        self.estado = EstadoReproduccion::Inactivo;
                        self.posicion_base = 0.0;
                        self.tiempo_inicio_play = None;
                    }
                }
            });

            if self.estado == EstadoReproduccion::Descargando {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Descargando audio..."); });
            }

            if let Some(err) = &self.mensaje_error {
                ui.colored_label(egui::Color32::RED, format!("Error: {err}"));
            }
        });
    }
}

impl RustTuneApp {
    fn posicion_actual(&self) -> f64 {
        self.posicion_base
            + self
                .tiempo_inicio_play
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
    }

    /// Host envía su estado cada 2 segundos para mantener al guest alineado.
    fn sync_periodico_host(&mut self) {
        if !self.es_host || self.estado_ws != EstadoWs::Conectado {
            return;
        }
        if self.estado != EstadoReproduccion::Reproduciendo {
            return;
        }
        let ahora = Instant::now();
        let debe = self
            .last_sync
            .map_or(true, |t| ahora.duration_since(t) >= Duration::from_secs(2));
        if debe {
            let url = if self.url_input.trim().is_empty() {
                None
            } else {
                Some(self.url_input.clone())
            };
            self.enviar_evento_ws(EventoControl::SyncState {
                url,
                position_seconds: self.posicion_actual(),
                is_playing: true,
            });
            self.last_sync = Some(ahora);
        }
    }

    fn ui_playlists(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Nombre:");
            ui.text_edit_singleline(&mut self.nueva_playlist_nombre);
            ui.label("Desc:");
            ui.text_edit_singleline(&mut self.nueva_playlist_desc);
            let puede = !self.nueva_playlist_nombre.trim().is_empty()
                && self.rx_crear_playlist.is_none();
            if ui.add_enabled(puede, egui::Button::new("Crear")).clicked() {
                self.crear_playlist();
            }
            if self.rx_crear_playlist.is_some() { ui.spinner(); }
        });

        if self.playlists.is_empty() {
            ui.label("No tienes playlists todavía.");
        } else {
            let clon = self.playlists.clone();
            for p in &clon {
                ui.horizontal(|ui| {
                    ui.label(format!("🎵 {} ({} canciones)", p.nombre, p.media_ids.len()));
                    let sel = self.playlist_seleccionada == p.id;
                    if ui.selectable_label(sel, "Seleccionar").clicked() {
                        self.playlist_seleccionada = p.id;
                    }
                    if ui.button("🗑").clicked() {
                        if let Some(id) = p.id {
                            self.eliminar_playlist(id);
                        }
                    }
                });
            }
        }

        ui.separator();

        // Añadir canción actual
        match (self.playlist_seleccionada, self.ultimo_media_id) {
            (Some(pid), Some(mid)) => {
                let nom = self.playlists.iter().find(|p| p.id == Some(pid))
                    .map(|p| p.nombre.clone()).unwrap_or_default();
                if ui.button(format!("➕ Añadir canción actual a '{nom}'")).clicked() {
                    self.agregar_a_playlist(pid, mid);
                }
            }
            (None, _) => { ui.label("Selecciona una playlist."); }
            (_, None) => { ui.label("Reproduce una canción primero."); }
        }

        // === NUEVO: Añadir por URL sin reproducir ===
        ui.horizontal(|ui| {
            ui.label("Añadir por URL (sin reproducir):");
            ui.text_edit_singleline(&mut self.nueva_url_playlist);
            let puede = !self.nueva_url_playlist.trim().is_empty()
                && self.playlist_seleccionada.is_some()
                && self.rx_agregar_por_url.is_none()
                && self.binarios_listos;
            if ui.add_enabled(puede, egui::Button::new("Añadir")).clicked() {
                if let Some(pid) = self.playlist_seleccionada {
                    let url = self.nueva_url_playlist.trim().to_string();
                    self.agregar_a_playlist_por_url(pid, url);
                }
            }
            if self.rx_agregar_por_url.is_some() { ui.spinner(); }
        });
    }

    fn ui_escucha_compartida(&mut self, ui: &mut egui::Ui) {
        match self.session_id_actual {
            Some(id) => {
                ui.horizontal(|ui| {
                    ui.label("Sesión:");
                    ui.monospace(id.to_string());
                });
                ui.horizontal(|ui| {
                    let txt = match self.estado_ws {
                        EstadoWs::Conectado => egui::RichText::new("🔌 Conectado").color(egui::Color32::GREEN),
                        EstadoWs::Conectando => egui::RichText::new("⏳ Conectando...").color(egui::Color32::YELLOW),
                        EstadoWs::Desconectado => egui::RichText::new("⚪ Desconectado").color(egui::Color32::GRAY),
                    };
                    ui.label(txt);
                    if self.estado_ws != EstadoWs::Desconectado && ui.button("Desconectar").clicked() {
                        self.desconectar_ws();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Invitar guest:");
                    ui.text_edit_singleline(&mut self.guest_username_input);
                    let puede = !self.guest_username_input.trim().is_empty()
                        && self.rx_invitar_guest.is_none();
                    if ui.add_enabled(puede, egui::Button::new("Invitar")).clicked() {
                        self.invitar_guest();
                    }
                });
            }
            None => {
                let hay = self.playlist_seleccionada.is_some();
                ui.horizontal(|ui| {
                    let txt = if hay { "🎬 Crear sesión" } else { "🎬 Crear (selecciona playlist)" };
                    if ui.add_enabled(hay, egui::Button::new(txt)).clicked() {
                        self.crear_sesion();
                    }
                    if self.rx_crear_sesion.is_some() { ui.spinner(); }
                });
                ui.horizontal(|ui| {
                    ui.label("Unirse (ID):");
                    ui.text_edit_singleline(&mut self.session_id_input);
                    let puede = Uuid::parse_str(self.session_id_input.trim()).is_ok();
                    if ui.add_enabled(puede, egui::Button::new("Unirse")).clicked() {
                        if let Ok(id) = Uuid::parse_str(self.session_id_input.trim()) {
                            self.conectar_al_ws(id, false);
                        }
                    }
                });
            }
        }
    }

    fn iniciar_descarga(&mut self, origen: OrigenCarga) {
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
            let r = descargar_audio(&url, &binarios).map(|a| (a, origen));
            let _ = tx.send(r);
        });
        self.rx_descarga = Some(rx);
        self.estado = EstadoReproduccion::Descargando;
        self.mensaje_error = None;
        // reset posición al empezar una nueva descarga
        self.posicion_base = 0.0;
        self.tiempo_inicio_play = None;
    }

    fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok((audio, origen))) => {
                    if let Some(rep) = &self.reproductor {
                        match rep.reproducir(&audio.bytes) {
                            Ok(_) => {
                                self.estado = EstadoReproduccion::Reproduciendo;
                                self.tiempo_inicio_play = Some(Instant::now());
                                println!("🎵 Reproduciendo: {}", audio.titulo);
                            }
                            Err(e) => {
                                self.mensaje_error = Some(e);
                                self.estado = EstadoReproduccion::Inactivo;
                            }
                        }
                    }

                    // Aplicar seek pendiente (si venía de un SyncState remoto)
                    if matches!(origen, OrigenCarga::Remoto) {
                        if let Some((pos, play)) = self.pending_seek.take() {
                            if let Some(rep) = &self.reproductor {
                                let _ = rep.buscar(pos);
                                self.posicion_base = pos;
                                if play {
                                    rep.reanudar();
                                    self.tiempo_inicio_play = Some(Instant::now());
                                    self.estado = EstadoReproduccion::Reproduciendo;
                                } else {
                                    rep.pausar();
                                    self.tiempo_inicio_play = None;
                                    self.estado = EstadoReproduccion::Pausado;
                                }
                            }
                        }
                    }

                    // === Solo si es LOCAL: guardar en Mongo + enviar TrackChange ===
                    if matches!(origen, OrigenCarga::Local) {
                        if let Some(mongo) = self.mongo.clone() {
                            let url_original = self.url_input.clone();
                            let titulo = audio.titulo.clone();
                            let duracion = audio.duracion_segundos;
                            let (tx_media, rx_media) = mpsc::channel();
                            crate::runtime().spawn(async move {
                                let item = MediaItem {
                                    id: None,
                                    titulo,
                                    url_original,
                                    duracion_segundos: duracion,
                                    fuente: "youtube".to_string(),
                                };
                                let _ = tx_media.send(mongo.insertar_media(item).await);
                            });
                            self.rx_media_insertado = Some(rx_media);
                        }
                        if self.estado_ws == EstadoWs::Conectado {
                            let url = self.url_input.clone();
                            self.enviar_evento_ws(EventoControl::TrackChange { url });
                        }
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
                    self.mensaje_error = Some("Hilo de descarga terminó.".into());
                    self.estado = EstadoReproduccion::Inactivo;
                    self.rx_descarga = None;
                }
            }
        }

        if let Some(rep) = &self.reproductor {
            if self.estado == EstadoReproduccion::Reproduciendo && rep.esta_vacio() {
                self.estado = EstadoReproduccion::Inactivo;
                self.posicion_base = 0.0;
                self.tiempo_inicio_play = None;
            }
        }
    }

    fn poll_ws(&mut self) {
        self.poll_conexion_ws();
        let mut eventos = Vec::new();
        if let Some(rx) = &self.rx_ws {
            while let Ok(m) = rx.try_recv() {
                eventos.push(m);
            }
        }
        let Some(mi_id) = self.usuario_id else { return };
        for msg in eventos {
            if msg.sender_id == mi_id {
                continue;
            }
            match msg.evento {
                EventoControl::Play { posicion_segundos } => {
                    if let Some(rep) = &self.reproductor {
                        rep.reanudar();
                        self.tiempo_inicio_play = Some(Instant::now());
                        self.posicion_base = posicion_segundos;
                        self.estado = EstadoReproduccion::Reproduciendo;
                    }
                }
                EventoControl::Pause { posicion_segundos } => {
                    if let Some(rep) = &self.reproductor {
                        rep.pausar();
                        self.posicion_base = posicion_segundos;
                        self.tiempo_inicio_play = None;
                        self.estado = EstadoReproduccion::Pausado;
                    }
                }
                EventoControl::Seek { posicion_segundos } => {
                    if let Some(rep) = &self.reproductor {
                        let _ = rep.buscar(posicion_segundos);
                        self.posicion_base = posicion_segundos;
                        if self.tiempo_inicio_play.is_some() {
                            self.tiempo_inicio_play = Some(Instant::now());
                        }
                    }
                }
                EventoControl::TrackChange { url } => {
                    println!("🎵 Cambio de pista remoto: {url}");
                    self.url_input = url;
                    self.pending_seek = Some((0.0, true));
                    self.iniciar_descarga(OrigenCarga::Remoto);
                }
                EventoControl::SyncState { url, position_seconds, is_playing } => {
                    let misma_url = url
                        .as_ref()
                        .map(|u| u == self.url_input.trim())
                        .unwrap_or(false);
                    if !misma_url {
                        if let Some(u) = url {
                            println!("🔄 Sync inicial: {u} @ {position_seconds:.1}s");
                            self.url_input = u;
                            self.pending_seek = Some((position_seconds, is_playing));
                            self.iniciar_descarga(OrigenCarga::Remoto);
                        }
                    } else {
                        // Mismo track: solo ajustar posición y estado
                        let drift = (self.posicion_actual() - position_seconds).abs();
                        if drift > 1.0 {
                            if let Some(rep) = &self.reproductor {
                                let _ = rep.buscar(position_seconds);
                                self.posicion_base = position_seconds;
                                if self.tiempo_inicio_play.is_some() {
                                    self.tiempo_inicio_play = Some(Instant::now());
                                }
                            }
                        }
                        if let Some(rep) = &self.reproductor {
                            if is_playing && self.estado != EstadoReproduccion::Reproduciendo {
                                rep.reanudar();
                                self.tiempo_inicio_play = Some(Instant::now());
                                self.estado = EstadoReproduccion::Reproduciendo;
                            } else if !is_playing && self.estado == EstadoReproduccion::Reproduciendo {
                                rep.pausar();
                                self.posicion_base = position_seconds;
                                self.tiempo_inicio_play = None;
                                self.estado = EstadoReproduccion::Pausado;
                            }
                        }
                    }
                }
            }
        }
    }

    fn enviar_evento_ws(&self, evento: EventoControl) {
        let (Some(c), Some(id)) = (&self.cliente_ws, self.usuario_id) else { return };
        c.enviar(id, evento);
    }

    fn crear_sesion(&mut self) {
        let Some(sb) = self.supabase.clone() else { return };
        let Some(host_id) = self.usuario_id else { return };
        let Some(pid) = self.playlist_seleccionada else {
            self.mensaje_error = Some("Selecciona una playlist.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = sb.crear_sesion(&pid.to_hex(), host_id).await;
            let _ = tx.send(r);
        });
        self.rx_crear_sesion = Some(rx);
    }

    fn poll_crear_sesion(&mut self) {
        let Some(rx) = &self.rx_crear_sesion else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(id)) => {
                println!("🎬 Sesión creada: {id}");
                self.session_id_actual = Some(id);
                self.rx_crear_sesion = None;
                self.conectar_al_ws(id, true);
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_crear_sesion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_crear_sesion = None; }
        }
    }

    fn conectar_al_ws(&mut self, session_id: Uuid, es_host: bool) {
        self.es_host = es_host;
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = crate::shared::client::conectar(session_id, 3000).await;
            let _ = tx.send(r);
        });
        self.rx_conexion_ws = Some(rx);
        self.session_id_actual = Some(session_id);
        self.estado_ws = EstadoWs::Conectando;
    }

    fn poll_conexion_ws(&mut self) {
        let Some(rx) = &self.rx_conexion_ws else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok((cliente, rx_recv))) => {
                println!("🔌 Conectado al WebSocket");
                self.cliente_ws = Some(cliente);
                self.rx_ws = Some(rx_recv);
                self.estado_ws = EstadoWs::Conectado;
                self.rx_conexion_ws = None;

                // Host envía estado actual para que el cache del servidor se actualice
                if self.es_host {
                    let url = if self.url_input.trim().is_empty() { None } else { Some(self.url_input.clone()) };
                    self.enviar_evento_ws(EventoControl::SyncState {
                        url,
                        position_seconds: self.posicion_actual(),
                        is_playing: self.estado == EstadoReproduccion::Reproduciendo,
                    });
                }
                // Guest NO hace nada: esperará el SyncState del servidor en poll_ws
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error WebSocket: {e}"));
                self.estado_ws = EstadoWs::Desconectado;
                self.session_id_actual = None;
                self.rx_conexion_ws = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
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
        self.es_host = false;
        self.last_sync = None;
    }

    fn invitar_guest(&mut self) {
        let Some(sb) = self.supabase.clone() else { return };
        let Some(sid) = self.session_id_actual else { return };
        let username = self.guest_username_input.trim().to_string();
        if username.is_empty() { return; }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let user = sb.buscar_usuario_por_username(&username).await?
                    .ok_or_else(|| format!("Usuario '{username}' no existe"))?;
                sb.asignar_guest(sid, user.id).await
            }.await;
            let _ = tx.send(r);
        });
        self.rx_invitar_guest = Some(rx);
    }

    fn poll_invitar_guest(&mut self) {
        let Some(rx) = &self.rx_invitar_guest else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(())) => {
                println!("✅ Guest invitado");
                self.guest_username_input.clear();
                self.rx_invitar_guest = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error invitando: {e}"));
                self.rx_invitar_guest = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_invitar_guest = None; }
        }
    }

    fn identificarme(&mut self) {
        let Some(sb) = self.supabase.clone() else { return };
        let username = self.username_input.trim().to_string();
        if username.is_empty() { return; }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                if let Some(u) = sb.buscar_usuario_por_username(&username).await? {
                    return Ok::<Uuid, String>(u.id);
                }
                match sb.insertar_usuario(&username).await {
                    Ok(id) => Ok(id),
                    Err(_) => {
                        if let Some(u) = sb.buscar_usuario_por_username(&username).await? {
                            Ok(u.id)
                        } else {
                            Err("No se pudo crear ni encontrar".to_string())
                        }
                    }
                }
            }.await;
            let _ = tx.send(r);
        });
        self.rx_usuario = Some(rx);
        self.estado_usuario = EstadoUsuario::Registrando;
    }

    fn crear_playlist(&mut self) {
        let Some(mongo) = self.mongo.clone() else { return };
        let nombre = self.nueva_playlist_nombre.trim().to_string();
        let desc = self.nueva_playlist_desc.trim().to_string();
        if nombre.is_empty() { return; }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let p = crate::db::models::Playlist {
                id: None, nombre, descripcion: desc,
                media_ids: vec![], creada_en: mongodb::bson::DateTime::now(),
            };
            let _ = tx.send(mongo.insertar_playlist(p).await);
        });
        self.rx_crear_playlist = Some(rx);
    }

    fn poll_crear_playlist(&mut self) {
        let Some(rx) = &self.rx_crear_playlist else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(id)) => {
                self.nueva_playlist_nombre.clear();
                self.nueva_playlist_desc.clear();
                self.playlist_seleccionada = Some(id);
                self.rx_crear_playlist = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_crear_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_crear_playlist = None; }
        }
    }

    fn cargar_playlists(&mut self) {
        let Some(mongo) = self.mongo.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.listar_playlists().await);
        });
        self.rx_playlists = Some(rx);
    }

    fn poll_playlists(&mut self) {
        let Some(rx) = &self.rx_playlists else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(ps)) => { self.playlists = ps; self.rx_playlists = None; }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error cargando playlists: {e}"));
                self.rx_playlists = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_playlists = None; }
        }
    }

    fn agregar_a_playlist(&mut self, pid: ObjectId, mid: ObjectId) {
        let Some(mongo) = self.mongo.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.agregar_media_a_playlist(&pid, &mid).await);
        });
        self.rx_agregar_a_playlist = Some(rx);
    }

    fn poll_agregar_a_playlist(&mut self) {
        let Some(rx) = &self.rx_agregar_a_playlist else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(())) => { self.rx_agregar_a_playlist = None; self.cargar_playlists(); }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_agregar_a_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_agregar_a_playlist = None; }
        }
    }

    fn eliminar_playlist(&mut self, id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.eliminar_playlist(&id).await);
        });
        self.rx_eliminar_playlist = Some(rx);
    }

    fn poll_eliminar_playlist(&mut self) {
        let Some(rx) = &self.rx_eliminar_playlist else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(())) => {
                self.playlist_seleccionada = None;
                self.rx_eliminar_playlist = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_eliminar_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_eliminar_playlist = None; }
        }
    }

    fn poll_media_insertado(&mut self) {
        let Some(rx) = &self.rx_media_insertado else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(id)) => { self.ultimo_media_id = Some(id); self.rx_media_insertado = None; }
            Ok(Err(e)) => {
                eprintln!("Error guardando media: {e}");
                self.rx_media_insertado = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_media_insertado = None; }
        }
    }

    fn agregar_a_playlist_por_url(&mut self, pid: ObjectId, url: String) {
        let Some(mongo) = self.mongo.clone() else { return };
        let Some(binarios) = self.binarios.clone() else { return };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let r = (|| -> Result<ObjectId, String> {
                let (titulo, duracion) = obtener_metadatos(&url, &binarios)?;
                crate::runtime().block_on(async {
                    let item = MediaItem {
                        id: None, titulo, url_original: url,
                        duracion_segundos: duracion,
                        fuente: "youtube".to_string(),
                    };
                    let mid = mongo.insertar_media(item).await?;
                    mongo.agregar_media_a_playlist(&pid, &mid).await?;
                    Ok(mid)
                })
            })();
            let _ = tx.send(r);
        });
        self.rx_agregar_por_url = Some(rx);
    }

    fn poll_agregar_por_url(&mut self) {
        let Some(rx) = &self.rx_agregar_por_url else { return };
        let r = rx.try_recv();
        match r {
            Ok(Ok(_)) => {
                println!("✅ Canción añadida por URL");
                self.nueva_url_playlist.clear();
                self.rx_agregar_por_url = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_agregar_por_url = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_agregar_por_url = None; }
        }
    }

    // Polls de conexiones (sin cambios respecto a la versión anterior)
    fn poll_setup(&mut self) {
        let Some(rx) = &self.rx_setup else { return };
        match rx.try_recv() {
            Ok(Ok(r)) => { self.binarios = Some(r); self.binarios_listos = true; self.rx_setup = None; }
            Ok(Err(e)) => { self.mensaje_error = Some(format!("Error: {e}")); self.rx_setup = None; }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_setup = None; }
        }
    }

    fn poll_mongo(&mut self) {
        let Some(rx) = &self.rx_mongo else { return };
        match rx.try_recv() {
            Ok(Ok(c)) => {
                self.mongo = Some(c); self.mongo_listo = true; self.rx_mongo = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => { self.mensaje_error = Some(format!("Error: {e}")); self.rx_mongo = None; }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_mongo = None; }
        }
    }

    fn poll_supabase(&mut self) {
        let Some(rx) = &self.rx_supabase else { return };
        match rx.try_recv() {
            Ok(Ok(c)) => { self.supabase = Some(c); self.supabase_listo = true; self.rx_supabase = None; }
            Ok(Err(e)) => { self.mensaje_error = Some(format!("Error: {e}")); self.rx_supabase = None; }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.rx_supabase = None; }
        }
    }

    fn poll_usuario(&mut self) {
        let Some(rx) = &self.rx_usuario else { return };
        match rx.try_recv() {
            Ok(Ok(id)) => { self.usuario_id = Some(id); self.estado_usuario = EstadoUsuario::Identificado; self.rx_usuario = None; }
            Ok(Err(e)) => { self.mensaje_error = Some(format!("Error: {e}")); self.estado_usuario = EstadoUsuario::SinIdentificar; self.rx_usuario = None; }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => { self.estado_usuario = EstadoUsuario::SinIdentificar; self.rx_usuario = None; }
        }
    }
}