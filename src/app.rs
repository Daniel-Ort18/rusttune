// ===== Estados y estructura principal de la aplicación =====
use crate::db::models::{MediaItem, Playlist};
use crate::db::mongo::MongoClient;
use crate::db::supabase::{SharedSession, SupabaseClientWrapper};
use crate::media::{descargar_audio, obtener_metadatos, AudioDescargado, Reproductor};
use crate::setup::{preparar_binarios, RutasBinarios};
use crate::shared::client::{ClienteWs, EventoControl, MensajeWs};
use eframe::egui;
use mongodb::bson::oid::ObjectId;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

mod playback;
mod playlists;
mod services;
mod sharing;
mod skin;
mod ui;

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

#[derive(PartialEq, Eq, Clone, Copy)]
enum PanelTab {
    Reproduccion,
    Playlists,
    Compartida,
    Cuenta,
}

fn siguiente_estado_pestana(actual: PanelTab, abierta: bool, destino: PanelTab) -> (PanelTab, bool) {
    if abierta && actual == destino {
        (actual, false)
    } else {
        (destino, true)
    }
}

/// Define las opciones disponibles para repetir canciones.
#[derive(PartialEq, Eq, Clone, Copy, Debug, Default)]
enum ModoRepeticion {
    #[default]
    Ninguno,
    TodaLaLista,
    UnaSola,
}

impl ModoRepeticion {
    fn siguiente_estado(self) -> Self {
        match self {
            Self::Ninguno => Self::TodaLaLista,
            Self::TodaLaLista => Self::UnaSola,
            Self::UnaSola => Self::Ninguno,
        }
    }

    fn etiqueta(self) -> &'static str {
        match self {
            Self::Ninguno => "REP",
            Self::TodaLaLista => "REP TODO",
            Self::UnaSola => "REP 1",
        }
    }
}

const SKIN_WIDTH: f32 = 280.0;
const SKIN_HEIGHT: f32 = 540.0;
const PLAYER_HEIGHT: f32 = 116.0;
const QUEUE_ROW_HEIGHT: f32 = 20.0;
const FRAME_LEFT_WIDTH: f32 = 11.0;
const FRAME_RIGHT_WIDTH: f32 = 15.0;
const FRAME_VERTICAL_WIDTH: f32 = 1.0;
const FRAME_WIDTH: f32 = FRAME_LEFT_WIDTH + FRAME_RIGHT_WIDTH;
const FRAME_HEIGHT: f32 = FRAME_VERTICAL_WIDTH * 2.0;

pub struct RustTuneApp {
    url_input: String,
    titulo_actual: Option<String>,
    estado: EstadoReproduccion,
    reproductor: Option<Reproductor>,
    rx_descarga: Option<Receiver<Result<(AudioDescargado, OrigenCarga), String>>>,
    mensaje_error: Option<String>,

    // ===== Posición y búsqueda de reproducción =====
    posicion_base: f64,
    tiempo_inicio_play: Option<Instant>,
    pending_seek: Option<(f64, bool)>,
    duracion_actual: f64,
    seek_pos: f64,
    arrastrando_seek: bool,

    // ===== Seguimiento de reproducción de listas =====
    playlist_reproduciendo: Option<ObjectId>,
    indice_reproduciendo: usize,
    rx_cargar_media_playlist: Option<Receiver<Result<MediaItem, String>>>,

    // ===== Preferencias de reproducción =====
    volumen: f32, // Volumen del reproductor entre silencio y máximo.
    shuffle: bool, // Activa la selección aleatoria de canciones.
    modo_repeticion: ModoRepeticion, // Define cuándo repetir la canción o lista.

    // ===== Preparación de herramientas multimedia =====
    binarios_listos: bool,
    rx_setup: Option<Receiver<Result<RutasBinarios, String>>>,
    binarios: Option<RutasBinarios>,

    // ===== Conexión y estado de MongoDB =====
    mongo_listo: bool,
    rx_mongo: Option<Receiver<Result<MongoClient, String>>>,
    mongo: Option<MongoClient>,

    // ===== Conexión y estado de Supabase =====
    supabase_listo: bool,
    rx_supabase: Option<Receiver<Result<SupabaseClientWrapper, String>>>,
    supabase: Option<SupabaseClientWrapper>,

    // ===== Identidad y registro del usuario =====
    username_input: String,
    usuario_id: Option<Uuid>,
    estado_usuario: EstadoUsuario,
    rx_usuario: Option<Receiver<Result<Uuid, String>>>,

    // ===== Sesiones y comunicación WebSocket =====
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

    // ===== Listas de reproducción =====
    playlists: Vec<Playlist>,
    rx_playlists: Option<Receiver<Result<Vec<Playlist>, String>>>,
    rx_crear_playlist: Option<Receiver<Result<ObjectId, String>>>,
    rx_agregar_a_playlist: Option<Receiver<Result<(), String>>>,
    rx_eliminar_playlist: Option<Receiver<Result<(), String>>>,
    nueva_playlist_nombre: String,
    nueva_playlist_desc: String,
    playlist_seleccionada: Option<ObjectId>,
    ultimo_media_id: Option<ObjectId>,
    rx_media_insertado: Option<Receiver<Result<ObjectId, String>>>,
    nueva_url_playlist: String,
    rx_agregar_por_url: Option<Receiver<Result<ObjectId, String>>>,

    // ===== Canciones de lista y eliminación individual =====
    medias_playlist_actual: Vec<(ObjectId, String)>,
    medias_playlist_id: Option<ObjectId>,
    rx_medias_playlist: Option<Receiver<(ObjectId, Result<Vec<(ObjectId, String)>, String>)>>,
    rx_quitar_de_playlist: Option<Receiver<Result<(), String>>>,

    // ===== Sesiones compartidas e invitaciones =====
    mis_sesiones: Vec<SharedSession>,
    invitaciones_pendientes: Vec<SharedSession>,
    rx_listar_sesiones: Option<Receiver<Result<(Vec<SharedSession>, Vec<SharedSession>), String>>>,
    ultimo_poll_sesiones: Option<Instant>,
    rx_aceptar_invitacion: Option<Receiver<Result<Uuid, String>>>,
    rx_rechazar_invitacion: Option<Receiver<Result<Uuid, String>>>,
    sesion_confirmar_eliminacion: Option<Uuid>,
    rx_eliminar_sesion: Option<Receiver<Result<Uuid, String>>>,
    skin_main: Option<egui::TextureHandle>,
    skin_buttons: Option<egui::TextureHandle>,
    skin_playlist: Option<egui::TextureHandle>,
    panel_tab: PanelTab,
    panel_abierto: bool,
    altura_panel_aplicada: bool,
}

impl Default for RustTuneApp {
    // ===== Inicialización de servicios y estado =====
    fn default() -> Self {
        let reproductor = Reproductor::nuevo().ok();

        crate::runtime().spawn(async {
            if let Err(e) = crate::shared::server::iniciar_servidor(3000).await {
                eprintln!("Error servidor WebSocket: {e}");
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
                let uri = std::env::var("MONGODB_URI").map_err(|_| "Falta MONGODB_URI".to_string())?;
                MongoClient::conectar(&uri).await
            });
            let _ = tx_mongo.send(r);
        });
        let (tx_sb, rx_sb) = mpsc::channel();
        thread::spawn(move || {
            let r = (|| -> Result<SupabaseClientWrapper, String> {
                let url =
                    std::env::var("SUPABASE_URL").map_err(|_| "Falta SUPABASE_URL".to_string())?;
                let key = std::env::var("SUPABASE_ANON_KEY")
                    .map_err(|_| "Falta SUPABASE_ANON_KEY".to_string())?;
                SupabaseClientWrapper::conectar(&url, &key)
            })();
            let _ = tx_sb.send(r);
        });

        Self {
            url_input: String::new(),
            titulo_actual: None,
            estado: EstadoReproduccion::Inactivo,
            reproductor,
            rx_descarga: None,
            mensaje_error: None,
            posicion_base: 0.0,
            tiempo_inicio_play: None,
            pending_seek: None,
            duracion_actual: 0.0,
            seek_pos: 0.0,
            arrastrando_seek: false,
            playlist_reproduciendo: None,
            indice_reproduciendo: 0,
            rx_cargar_media_playlist: None,
            volumen: 1.0,
            shuffle: false,
            modo_repeticion: ModoRepeticion::Ninguno,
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
            medias_playlist_actual: Vec::new(),
            medias_playlist_id: None,
            rx_medias_playlist: None,
            rx_quitar_de_playlist: None,
            mis_sesiones: Vec::new(),
            invitaciones_pendientes: Vec::new(),
            rx_listar_sesiones: None,
            ultimo_poll_sesiones: None,
            rx_aceptar_invitacion: None,
            rx_rechazar_invitacion: None,
            sesion_confirmar_eliminacion: None,
            rx_eliminar_sesion: None,
            skin_main: None,
            skin_buttons: None,
            skin_playlist: None,
            panel_tab: PanelTab::Reproduccion,
            panel_abierto: false,
            altura_panel_aplicada: false,
        }
    }
}

impl RustTuneApp {
    // ===== Configuración inicial de la interfaz =====
    pub fn new(ctx: &egui::Context, error_configuracion: Option<String>) -> Self {
        let font_error = skin::configurar_fuente_times_new_roman(ctx).err();
        let mut app = Self::default();
        if let Some(rep) = &app.reproductor {
            rep.set_volume(app.volumen);
        }
        if let Some(error) = error_configuracion {
            eprintln!("{error}");
            app.mensaje_error = Some(error);
        }
        if let Some(error) = font_error {
            eprintln!("{error}");
            app.mensaje_error = Some(error);
        }
        app
    }
}

