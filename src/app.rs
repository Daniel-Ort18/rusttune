// src/app.rs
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

/// Modo de repetición del reproductor.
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

    // Tracking de posición
    posicion_base: f64,
    tiempo_inicio_play: Option<Instant>,
    pending_seek: Option<(f64, bool)>,
    duracion_actual: f64,
    seek_pos: f64,
    arrastrando_seek: bool,

    // Reproducción de playlist
    playlist_reproduciendo: Option<ObjectId>,
    indice_reproduciendo: usize,
    rx_cargar_media_playlist: Option<Receiver<Result<MediaItem, String>>>,

    // --- Nuevas funciones de reproductor ---
    volumen: f32,                     // 0.0 ..= 1.0
    shuffle: bool,                    // modo aleatorio
    modo_repeticion: ModoRepeticion,  // repetir

    // Setup
    binarios_listos: bool,
    rx_setup: Option<Receiver<Result<RutasBinarios, String>>>,
    binarios: Option<RutasBinarios>,

    // MongoDB
    mongo_listo: bool,
    rx_mongo: Option<Receiver<Result<MongoClient, String>>>,
    mongo: Option<MongoClient>,

    // Supabase
    supabase_listo: bool,
    rx_supabase: Option<Receiver<Result<SupabaseClientWrapper, String>>>,
    supabase: Option<SupabaseClientWrapper>,

    // Identificación
    username_input: String,
    usuario_id: Option<Uuid>,
    estado_usuario: EstadoUsuario,
    rx_usuario: Option<Receiver<Result<Uuid, String>>>,

    // WebSocket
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

    // Playlists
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

    // --- Listado de canciones y eliminación individual ---
    medias_playlist_actual: Vec<(ObjectId, String)>,
    medias_playlist_id: Option<ObjectId>,
    rx_medias_playlist: Option<Receiver<(ObjectId, Result<Vec<(ObjectId, String)>, String>)>>,
    rx_quitar_de_playlist: Option<Receiver<Result<(), String>>>,

    // Sesiones e invitaciones
    mis_sesiones: Vec<SharedSession>,
    invitaciones_pendientes: Vec<SharedSession>,
    rx_listar_sesiones: Option<Receiver<Result<(Vec<SharedSession>, Vec<SharedSession>), String>>>,
    ultimo_poll_sesiones: Option<Instant>,
    rx_aceptar_invitacion: Option<Receiver<Result<Uuid, String>>>,
    rx_rechazar_invitacion: Option<Receiver<Result<Uuid, String>>>,
    skin_main: Option<egui::TextureHandle>,
    skin_buttons: Option<egui::TextureHandle>,
    skin_playlist: Option<egui::TextureHandle>,
    panel_tab: PanelTab,
    panel_abierto: bool,
    altura_panel_aplicada: bool,
}

impl Default for RustTuneApp {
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
    pub fn new(ctx: &egui::Context) -> Self {
        let font_error = configurar_fuente_times_new_roman(ctx).err();
        let mut app = Self::default();
        if let Some(rep) = &app.reproductor {
            rep.set_volume(app.volumen);
        }
        if let Some(error) = font_error {
            eprintln!("{error}");
            app.mensaje_error = Some(error);
        }
        app
    }
}

impl eframe::App for RustTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.cargar_skin(&ctx);
        configurar_visuales_gothamp(&ctx);
        actualizar_zoom_responsivo(&ctx, self.panel_abierto);

        let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
        let toggle_fullscreen = ctx.input(|input| input.key_pressed(egui::Key::F11));
        let exit_fullscreen = fullscreen
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if toggle_fullscreen || exit_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }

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
        self.poll_cargar_media_playlist();
        self.poll_medias_playlist();
        self.poll_quitar_de_playlist();
        self.poll_sesiones_periodico();
        self.poll_sesiones_resultado();
        self.poll_aceptar_invitacion();
        self.poll_rechazar_invitacion();
        self.sync_periodico_host();
        ctx.request_repaint_after(Duration::from_millis(250));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let available = ui.available_rect_before_wrap();
                let inner_rect = egui::Rect::from_min_max(
                    available.min
                        + egui::vec2(FRAME_LEFT_WIDTH, FRAME_VERTICAL_WIDTH),
                    available.max
                        - egui::vec2(FRAME_RIGHT_WIDTH, FRAME_VERTICAL_WIDTH),
                );
                let panel_height = if self.panel_abierto {
                    SKIN_HEIGHT
                } else {
                    PLAYER_HEIGHT
                };
                let size = egui::vec2(
                    SKIN_WIDTH.min(inner_rect.width()),
                    panel_height.min(inner_rect.height()),
                );
                let origin = inner_rect.min + (inner_rect.size() - size) * 0.5;
                let skin_rect = egui::Rect::from_min_size(origin, size);
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("gothamp-responsive-layout")
                        .max_rect(skin_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_width(SKIN_WIDTH);
                        self.ui_skin_player(ui);
                        if self.panel_abierto {
                            self.ui_playlist_workspace(ui);
                        }
                    },
                );
            });

        if self.altura_panel_aplicada != self.panel_abierto && !fullscreen {
            let width = ctx.input(|input| {
                input
                    .viewport()
                    .inner_rect
                    .map(|rect| rect.width())
                    .unwrap_or(306.0)
            });
            let panel_height = if self.panel_abierto {
                SKIN_HEIGHT
            } else {
                PLAYER_HEIGHT
            };
            let height = panel_height + FRAME_HEIGHT;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
            self.altura_panel_aplicada = self.panel_abierto;
        }

        let window_border = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            ui.scope_id().with("gothamp-window-border"),
        ));
        let border_rect = ctx.content_rect().shrink(0.5);
        if let Some(texture) = &self.skin_playlist {
            let texture_id = texture.id();
            let uv = |x: f32, y: f32| egui::pos2(x / 280.0, y / 257.0);
            let top_border = egui::Rect::from_min_max(uv(0.0, 1.0), uv(280.0, 2.0));
            let bottom_border = egui::Rect::from_min_max(uv(0.0, 19.0), uv(280.0, 20.0));
            window_border.image(
                texture_id,
                egui::Rect::from_min_max(
                    border_rect.min,
                    egui::pos2(border_rect.max.x, border_rect.min.y + 1.0),
                ),
                top_border,
                egui::Color32::WHITE,
            );
            window_border.image(
                texture_id,
                egui::Rect::from_min_max(
                    egui::pos2(border_rect.min.x, border_rect.max.y - 1.0),
                    border_rect.max,
                ),
                bottom_border,
                egui::Color32::WHITE,
            );

            let left_rail = egui::Rect::from_min_max(uv(0.0, 42.0), uv(11.0, 50.0));
            let right_rail = egui::Rect::from_min_max(uv(36.0, 42.0), uv(51.0, 50.0));
            let left_handle = egui::Rect::from_min_max(uv(0.0, 50.0), uv(11.0, 65.0));
            let right_handle = egui::Rect::from_min_max(uv(36.0, 50.0), uv(51.0, 65.0));
            let left_width = FRAME_LEFT_WIDTH;
            let right_width = FRAME_RIGHT_WIDTH;
            let rail_top = border_rect.min.y + 1.0;
            let rail_bottom = border_rect.max.y - 1.0;
            let mut y = rail_top;
            while y < rail_bottom {
                let height = 8.0_f32.min(rail_bottom - y);
                let left_rect = egui::Rect::from_min_size(
                    egui::pos2(border_rect.min.x, y),
                    egui::vec2(left_width, height),
                );
                let right_rect = egui::Rect::from_min_size(
                    egui::pos2(border_rect.max.x - right_width, y),
                    egui::vec2(right_width, height),
                );
                window_border.image(texture_id, left_rect, left_rail, egui::Color32::WHITE);
                window_border.image(texture_id, right_rect, right_rail, egui::Color32::WHITE);
                y += height;
            }

            let middle = border_rect.center().y;
            window_border.image(
                texture_id,
                egui::Rect::from_min_size(
                    egui::pos2(border_rect.min.x, middle - 7.5),
                    egui::vec2(left_width, 15.0),
                ),
                left_handle,
                egui::Color32::WHITE,
            );
            window_border.image(
                texture_id,
                egui::Rect::from_min_size(
                    egui::pos2(border_rect.max.x - right_width, middle - 7.5),
                    egui::vec2(right_width, 15.0),
                ),
                right_handle,
                egui::Color32::WHITE,
            );
        }
    }
}

impl RustTuneApp {
    fn alternar_pestana(&mut self, tab: PanelTab) {
        (self.panel_tab, self.panel_abierto) =
            siguiente_estado_pestana(self.panel_tab, self.panel_abierto, tab);
    }

    fn abrir_pestana(&mut self, tab: PanelTab) {
        self.panel_tab = tab;
        self.panel_abierto = true;
    }

    fn cargar_skin(&mut self, ctx: &egui::Context) {
        if self.skin_main.is_none() {
            let image = decodificar_bmp(include_bytes!("../assets/gothamp/main.bmp"), false)
                .expect("El fondo principal de Gothamp debe ser un BMP válido");
            self.skin_main =
                Some(ctx.load_texture("gothamp-main", image, egui::TextureOptions::NEAREST));
        }
        if self.skin_buttons.is_none() {
            let image = decodificar_bmp(include_bytes!("../assets/gothamp/cbuttons.bmp"), true)
                .expect("Los botones de Gothamp deben ser un BMP válido");
            self.skin_buttons =
                Some(ctx.load_texture("gothamp-buttons", image, egui::TextureOptions::NEAREST));
        }
        if self.skin_playlist.is_none() {
            let image = decodificar_bmp(include_bytes!("../assets/gothamp/pledit.bmp"), false)
                .expect("La ventana de playlist de Gothamp debe ser un BMP válido");
            self.skin_playlist = Some(ctx.load_texture(
                "gothamp-playlist",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
    }

    fn ui_skin_player(&mut self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(275.0, 116.0), egui::Sense::hover());
        let Some(main) = &self.skin_main else { return };
        let painter = ui.painter_at(rect);
        painter.image(
            main.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        let title = self
            .titulo_actual
            .as_deref()
            .or_else(|| self.url_input.rsplit('/').next())
            .filter(|part| !part.is_empty())
            .unwrap_or("RUSTTUNE // GOTHAMP");
        painter.text(
            rect.min + egui::vec2(114.0, 30.0),
            egui::Align2::LEFT_CENTER,
            title.chars().take(50).collect::<String>(),
            egui::FontId::proportional(8.0),
            egui::Color32::from_rgb(220, 48, 54),
        );
        let playback_tab_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(181.0, 51.0), egui::vec2(24.0, 24.0));
        if ui
            .interact(
                playback_tab_rect,
                ui.scope_id().with("gothamp-playback-tab"),
                egui::Sense::click(),
            )
            .on_hover_text("Reproducción")
            .clicked()
        {
            self.alternar_pestana(PanelTab::Reproduccion);
        }
        painter.text(
            rect.min + egui::vec2(59.0, 40.0),
            egui::Align2::LEFT_CENTER,
            format!(
                "{}\n{}",
                format_tiempo(self.posicion_actual()),
                format_tiempo_points(self.duracion_actual)
            ),
            egui::FontId::proportional(12.0),
            egui::Color32::from_rgb(225, 225, 225),
        );

        if let Some(buttons_id) = self.skin_buttons.as_ref().map(egui::TextureHandle::id) {
            let mut action = None;
            for (index, x) in [11.0, 42.0, 73.0, 105.0, 137.0, 167.0]
                .into_iter()
                .enumerate()
            {
                let button_rect = egui::Rect::from_min_size(
                    rect.min + egui::vec2(x, 86.0),
                    egui::vec2(22.0, 18.0),
                );
                let response = ui.interact(
                    button_rect,
                    ui.scope_id().with(("gothamp-button", index)),
                    egui::Sense::click(),
                );
                let row = if response.hovered() || response.is_pointer_button_down_on() {
                    1.0
                } else {
                    0.0
                };
                let uv = egui::Rect::from_min_max(
                    egui::pos2(index as f32 * 22.0 / 133.0, row * 0.5),
                    egui::pos2((index as f32 * 22.0 + 22.0) / 133.0, (row + 1.0) * 0.5),
                );
                painter.image(buttons_id, button_rect, uv, egui::Color32::WHITE);
                if response.clicked() {
                    action = Some(index);
                }
            }
            if let Some(index) = action {
                self.accion_boton_skin(index);
            }
        }

        let close_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(263.0, 0.0), egui::vec2(12.0, 13.0));
        if ui
            .interact(
                close_rect,
                ui.scope_id().with("gothamp-close"),
                egui::Sense::click(),
            )
            .clicked()
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let drag_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(20.0, 0.0), egui::vec2(228.0, 15.0));
        let drag = ui.interact(
            drag_rect,
            ui.scope_id().with("gothamp-drag"),
            egui::Sense::drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let fullscreen = ui
            .ctx()
            .input(|input| input.viewport().fullscreen.unwrap_or(false));
        let fullscreen_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(249.0, 0.0), egui::vec2(13.0, 13.0));
        let fullscreen_response = ui.interact(
            fullscreen_rect,
            ui.scope_id().with("gothamp-fullscreen"),
            egui::Sense::click(),
        );
        let icon = fullscreen_rect.shrink(3.0);
        let icon_stroke = egui::Stroke::new(0.0, egui::Color32::from_rgb(220, 48, 54));
        ui.painter()
            .line_segment([icon.left_top(), icon.right_top()], icon_stroke);
        ui.painter()
            .line_segment([icon.right_top(), icon.right_bottom()], icon_stroke);
        ui.painter()
            .line_segment([icon.right_bottom(), icon.left_bottom()], icon_stroke);
        ui.painter()
            .line_segment([icon.left_bottom(), icon.left_top()], icon_stroke);
        let fullscreen_response = fullscreen_response.on_hover_text(if fullscreen {
            "Salir de pantalla completa (F11)"
        } else {
            "Pantalla completa (F11)"
        });
        if fullscreen_response.clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }

        let account_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(260.0, 87.0), egui::vec2(24.0, 24.0));
        if ui
            .interact(
                account_rect,
                ui.scope_id().with("gothamp-account-shortcut"),
                egui::Sense::click(),
            )
            .on_hover_text("Cuenta")
            .clicked()
        {
            self.alternar_pestana(PanelTab::Cuenta);
        }

        let add_track_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(167.0, 85.0), egui::vec2(22.0, 22.0));
        let add_track_response = ui
            .interact(
                add_track_rect,
                ui.scope_id().with("gothamp-add-current-track"),
                egui::Sense::click(),
            )
            .on_hover_text("Añadir la canción actual a la lista seleccionada");
        if add_track_response.clicked() {
            self.agregar_cancion_actual_a_lista();
        }

        for (index, x) in [189.0, 214.0].into_iter().enumerate() {
            let panel_rect =
                egui::Rect::from_min_size(rect.min + egui::vec2(x, 87.0), egui::vec2(22.0, 18.0));
            let response = ui.interact(
                panel_rect,
                ui.scope_id().with(("gothamp-panel", index)),
                egui::Sense::click(),
            );
            let response = response
                .on_hover_text(if index == 0 { "Listas" } else { "Escucha compartida" });
            if response.clicked() {
                let tab = if index == 0 {
                    PanelTab::Playlists
                } else {
                    PanelTab::Compartida
                };
                self.alternar_pestana(tab);
            }
        }
    }

    fn ui_playlist_workspace(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(egui::Color32::BLACK)
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 92, 92)))
            .corner_radius(egui::CornerRadius::ZERO)
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                let (header_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 20.0),
                    egui::Sense::hover(),
                );
                if let Some(texture) = &self.skin_playlist {
                    ui.painter().image(
                        texture.id(),
                        header_rect,
                        egui::Rect::from_min_max(
                            egui::pos2(0.0, 0.0),
                            egui::pos2(header_rect.width() / 280.0, 20.0 / 257.0),
                        ),
                        egui::Color32::WHITE,
                    );
                    let title_patch = egui::Rect::from_min_size(
                        header_rect.min + egui::vec2(58.0, 0.0),
                        egui::vec2(38.0, 20.0),
                    );
                    ui.painter().image(
                        texture.id(),
                        title_patch,
                        egui::Rect::from_min_max(
                            egui::pos2(5.0 / 280.0, 0.0),
                            egui::pos2(35.0 / 280.0, 20.0 / 257.0),
                        ),
                        egui::Color32::WHITE,
                    );
                    let title = match self.panel_tab {
                        PanelTab::Reproduccion => "REPRODUCCION",
                        PanelTab::Playlists => "LISTAS",
                        PanelTab::Compartida => "ESCUCHA COMPARTIDA",
                        PanelTab::Cuenta => "CUENTA",
                    };
                    ui.painter().text(
                        title_patch.center(),
                        egui::Align2::CENTER_CENTER,
                        title,
                        egui::FontId::proportional(8.0),
                        egui::Color32::WHITE,
                    );
                }

                egui::Frame::new()
                    .fill(egui::Color32::BLACK)
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(116, 22, 29)))
                    .corner_radius(egui::CornerRadius::ZERO)
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (tab, label) in [
                                (PanelTab::Reproduccion, "REPRODUCCION"),
                                (PanelTab::Playlists, "LISTAS"),
                                (PanelTab::Compartida, "COMPARTIR"),
                                (PanelTab::Cuenta, "CUENTA"),
                            ] {
                                let selected = self.panel_tab == tab;
                                if ui.selectable_label(selected, label).clicked() {
                                    self.alternar_pestana(tab);
                                }
                            }
                        });
                        ui.separator();

                        let scroll_max_height = (ui.available_height() - 42.0).max(120.0);
                        egui::ScrollArea::vertical()
                            .max_height(scroll_max_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.panel_tab {
                                PanelTab::Reproduccion => self.ui_reproduccion(ui),
                                PanelTab::Playlists => self.ui_playlist_tab(ui),
                                PanelTab::Compartida => self.ui_compartida_tab(ui),
                                PanelTab::Cuenta => self.ui_cuenta_tab(ui),
                            });

                        ui.separator();
                        if let Some(error) = &self.mensaje_error {
                            ui.colored_label(egui::Color32::from_rgb(226, 49, 56), error);
                        } else {
                            ui.label(
                                egui::RichText::new("RUSTTUNE")
                                    .color(egui::Color32::from_rgb(149, 149, 149)),
                            );
                        }
                    });
            });
    }

    fn ui_reproduccion(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("FUENTE / URL").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.horizontal(|ui| {
            let input_width = (ui.available_width() - 54.0).max(80.0);
            ui.add_sized(
                egui::vec2(input_width, 22.0),
                egui::TextEdit::singleline(&mut self.url_input).hint_text("https://..."),
            );
            let puede_cargar = self.binarios_listos
                && matches!(self.estado, EstadoReproduccion::Inactivo)
                && !self.url_input.trim().is_empty();
            if ui
                .add_enabled(puede_cargar, egui::Button::new("CARGAR"))
                .clicked()
            {
                self.iniciar_descarga(OrigenCarga::Local);
            }
        });

        ui.horizontal(|ui| {
            let estado = match self.estado {
                EstadoReproduccion::Inactivo => "DETENIDO",
                EstadoReproduccion::Descargando => "DESCARGANDO",
                EstadoReproduccion::Reproduciendo => "REPRODUCIENDO",
                EstadoReproduccion::Pausado => "EN PAUSA",
            };
            ui.label(egui::RichText::new(estado).color(egui::Color32::from_rgb(220, 48, 54)));
            if !self.binarios_listos {
                ui.label("INICIANDO HERRAMIENTAS...");
            }
        });

        if self.estado == EstadoReproduccion::Descargando {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Descargando audio...");
            });
        }
        if self.rx_cargar_media_playlist.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Cargando canción de la lista...");
            });
        }

        if self.duracion_actual > 0.0
            && matches!(
                self.estado,
                EstadoReproduccion::Reproduciendo | EstadoReproduccion::Pausado
            )
        {
            if !self.arrastrando_seek {
                self.seek_pos = self.posicion_actual().min(self.duracion_actual);
            }
            ui.horizontal(|ui| {
                ui.label(format_tiempo_points(self.posicion_actual()));
                let slider_width = (ui.available_width() - 42.0).max(80.0);
                let response = ui.add_sized(
                    egui::vec2(slider_width, 18.0),
                    egui::Slider::new(&mut self.seek_pos, 0.0..=self.duracion_actual)
                        .show_value(false),
                );
                ui.label(format_tiempo_points(self.duracion_actual));
                self.arrastrando_seek = response.dragged();
                if response.drag_stopped() {
                    self.buscar_posicion(self.seek_pos);
                    if self.estado_ws == EstadoWs::Conectado {
                        self.enviar_evento_ws(EventoControl::Seek {
                            posicion_segundos: self.seek_pos,
                        });
                    }
                }
            });
        }

        egui::Frame::new()
            .fill(egui::Color32::from_rgb(8, 8, 8))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 22, 28)))
            .corner_radius(egui::CornerRadius::ZERO)
            .inner_margin(egui::Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("VOL").color(egui::Color32::from_rgb(220, 48, 54)));
                    let mut vol_pct = self.volumen * 100.0;
                    let slider_w = (ui.available_width() - 38.0).max(45.0);
                    let resp = ui.add_sized(
                        egui::vec2(slider_w, 18.0),
                        egui::Slider::new(&mut vol_pct, 0.0..=100.0).show_value(false),
                    );
                    if resp.changed() {
                        self.volumen = (vol_pct / 100.0).clamp(0.0, 1.0);
                        if let Some(rep) = &self.reproductor {
                            rep.set_volume(self.volumen);
                        }
                    }
                    ui.label(format!("{:>3.0}%", self.volumen * 100.0));
                });

                ui.horizontal(|ui| {
                    let color_activo = egui::Color32::from_rgb(220, 48, 54);
                    let color_inactivo = egui::Color32::from_rgb(149, 149, 149);
                    let aleatorio = egui::RichText::new("ALEATORIO").color(if self.shuffle {
                        color_activo
                    } else {
                        color_inactivo
                    });
                    if ui.selectable_label(self.shuffle, aleatorio).clicked() {
                        self.shuffle = !self.shuffle;
                    }
                    let repetir = egui::RichText::new(self.modo_repeticion.etiqueta()).color(
                        if self.modo_repeticion != ModoRepeticion::Ninguno {
                            color_activo
                        } else {
                            color_inactivo
                        },
                    );
                    if ui
                        .selectable_label(false, repetir)
                        .on_hover_text("Cambiar modo de repetición")
                        .clicked()
                    {
                        self.modo_repeticion = self.modo_repeticion.siguiente_estado();
                    }
                });
            });

        if let Some(playlist_id) = self.playlist_reproduciendo {
            let nombre = self
                .playlists
                .iter()
                .find(|playlist| playlist.id == Some(playlist_id))
                .map(|playlist| playlist.nombre.clone())
                .unwrap_or_else(|| "LISTA".to_string());
            ui.separator();
            ui.label(
                egui::RichText::new(format!("COLA // {nombre}"))
                    .color(egui::Color32::from_rgb(220, 48, 54)),
            );
            if self.medias_playlist_id != Some(playlist_id) || self.rx_medias_playlist.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("CARGANDO CANCIONES...");
                });
            } else if self.medias_playlist_actual.is_empty() {
                ui.label("LA LISTA NO TIENE CANCIONES.");
            } else {
                let canciones = self.medias_playlist_actual.clone();
                egui::Frame::new()
                    .fill(egui::Color32::BLACK)
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(72, 72, 72)))
                    .corner_radius(egui::CornerRadius::ZERO)
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("gothamp-queue", playlist_id))
                            .max_height(5.0 * QUEUE_ROW_HEIGHT)
                            .auto_shrink([false, false])
                            .show_rows(ui, QUEUE_ROW_HEIGHT, canciones.len(), |ui, row_range| {
                                for indice in row_range {
                                    let (_, titulo) = &canciones[indice];
                                    let actual = indice == self.indice_reproduciendo
                                        && self.playlist_reproduciendo == Some(playlist_id);
                                    let color = if actual {
                                        egui::Color32::WHITE
                                    } else {
                                        egui::Color32::from_rgb(220, 48, 54)
                                    };
                                    let marca = if actual { " " } else { " " };
                                    let texto = egui::RichText::new(format!(
                                        "{:02}  {} {}",
                                        indice + 1,
                                        marca,
                                        titulo
                                    ))
                                    .color(color);
                                    let response = ui.add_sized(
                                        egui::vec2(ui.available_width(), 18.0),
                                        egui::Button::new(texto).frame(false),
                                    );
                                    if response.clicked() {
                                        self.indice_reproduciendo = indice;
                                        self.cargar_cancion_de_playlist(playlist_id, indice);
                                    }
                                }
                            });
                    });
            }
            ui.horizontal(|ui| {
                if ui.button("SALIR").clicked() {
                    self.salir_de_playlist();
                }
            });
        }
    }

    fn ui_playlist_tab(&mut self, ui: &mut egui::Ui) {
        if self.estado_usuario != EstadoUsuario::Identificado {
            ui.label("IDENTIFÍCATE PARA VER TUS LISTAS.");
            if ui.button("IR A CUENTA").clicked() {
                self.abrir_pestana(PanelTab::Cuenta);
            }
        } else if !self.mongo_listo {
            ui.label("MONGODB NO DISPONIBLE.");
            ui.label("Comprueba la conexión y MONGODB_URI.");
        } else {
            self.ui_playlists(ui);
        }
    }

    fn ui_compartida_tab(&mut self, ui: &mut egui::Ui) {
        if self.estado_usuario != EstadoUsuario::Identificado {
            ui.label("IDENTIFÍCATE PARA USAR LA ESCUCHA COMPARTIDA.");
            if ui.button("IR A CUENTA").clicked() {
                self.abrir_pestana(PanelTab::Cuenta);
            }
            return;
        }

        if !self.invitaciones_pendientes.is_empty() {
            ui.label(
                egui::RichText::new("INVITACIONES").color(egui::Color32::from_rgb(220, 48, 54)),
            );
            for invitation in self.invitaciones_pendientes.clone() {
                ui.horizontal(|ui| {
                    let id = invitation.id.to_string();
                    ui.label(format!("{}...", &id[..8]));
                    if ui
                        .add_enabled(
                            self.rx_aceptar_invitacion.is_none(),
                            egui::Button::new("ACEPTAR"),
                        )
                        .clicked()
                    {
                        self.aceptar_invitacion(invitation.id);
                    }
                    if ui
                        .add_enabled(
                            self.rx_rechazar_invitacion.is_none(),
                            egui::Button::new("RECHAZAR"),
                        )
                        .clicked()
                    {
                        self.rechazar_invitacion(invitation.id);
                    }
                });
            }
            ui.separator();
        }

        if self.supabase_listo {
            self.ui_sesiones_existentes(ui);
            ui.separator();
        } else {
            ui.label("SUPABASE NO DISPONIBLE.");
        }

        if self.mongo_listo {
            self.ui_escucha_compartida(ui);
        } else {
            ui.label("MONGODB NO DISPONIBLE.");
        }
    }

    fn ui_cuenta_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("SERVICIOS").color(egui::Color32::from_rgb(220, 48, 54)));
        let estado_tools = if self.binarios_listos {
            "HERRAMIENTAS / LISTAS"
        } else if self.rx_setup.is_some() {
            "HERRAMIENTAS / INICIANDO"
        } else {
            "HERRAMIENTAS / NO DISPONIBLES"
        };
        let estado_mongo = if self.mongo_listo {
            "MONGO / CONECTADO"
        } else if self.rx_mongo.is_some() {
            "MONGO / CONECTANDO"
        } else {
            "MONGO / DESCONECTADO"
        };
        let estado_supabase = if self.supabase_listo {
            "SUPABASE / CONECTADO"
        } else if self.rx_supabase.is_some() {
            "SUPABASE / CONECTANDO"
        } else {
            "SUPABASE / DESCONECTADO"
        };
        ui.label(estado_tools);
        ui.label(estado_mongo);
        ui.label(estado_supabase);
        ui.separator();

        match self.estado_usuario {
            EstadoUsuario::SinIdentificar if self.supabase_listo => {
                ui.label(
                    egui::RichText::new("IDENTIFICACIÓN")
                        .color(egui::Color32::from_rgb(220, 48, 54)),
                );
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 104.0).max(80.0);
                    ui.add_sized(
                        egui::vec2(width, 22.0),
                        egui::TextEdit::singleline(&mut self.username_input).hint_text("Nombre"),
                    );
                    let ok = !self.username_input.trim().is_empty();
                    if ui
                        .add_enabled(ok, egui::Button::new("IDENTIFICARME"))
                        .clicked()
                    {
                        self.identificarme();
                    }
                });
            }
            EstadoUsuario::SinIdentificar => {
                ui.label("SUPABASE NO DISPONIBLE; REVISA SUPABASE_URL Y SUPABASE_ANON_KEY.");
            }
            EstadoUsuario::Registrando => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("REGISTRANDO...");
                });
            }
            EstadoUsuario::Identificado => {
                let id = self.usuario_id.map(id_corto).unwrap_or_default();
                ui.label(
                    egui::RichText::new(format!("USUARIO // {}", self.username_input))
                        .color(egui::Color32::from_rgb(220, 48, 54)),
                );
                ui.label(
                    egui::RichText::new(format!("ID // {id}")).font(egui::FontId::proportional(11.0)),
                );
            }
        }
    }

    fn accion_boton_skin(&mut self, index: usize) {
        match index {
            0 => self.anterior_cancion(),
            1 => match self.estado {
                EstadoReproduccion::Pausado => {
                    if let Some(rep) = &self.reproductor {
                        rep.reanudar();
                    }
                    self.tiempo_inicio_play = Some(Instant::now());
                    self.estado = EstadoReproduccion::Reproduciendo;
                    if self.estado_ws == EstadoWs::Conectado {
                        self.enviar_evento_ws(EventoControl::Play {
                            posicion_segundos: self.posicion_actual(),
                        });
                    }
                }
                EstadoReproduccion::Inactivo
                    if !self.url_input.trim().is_empty() && self.binarios_listos =>
                {
                    self.iniciar_descarga(OrigenCarga::Local);
                }
                _ => {}
            },
            2 => {
                if self.estado == EstadoReproduccion::Reproduciendo {
                    if let Some(rep) = &self.reproductor {
                        rep.pausar();
                    }
                    if let Some(t) = self.tiempo_inicio_play.take() {
                        self.posicion_base += t.elapsed().as_secs_f64();
                    }
                    self.estado = EstadoReproduccion::Pausado;
                    if self.estado_ws == EstadoWs::Conectado {
                        self.enviar_evento_ws(EventoControl::Pause {
                            posicion_segundos: self.posicion_actual(),
                        });
                    }
                }
            }
            3 => {
                if let Some(rep) = &self.reproductor {
                    rep.detener();
                }
                self.estado = EstadoReproduccion::Inactivo;
                self.posicion_base = 0.0;
                self.tiempo_inicio_play = None;
                self.duracion_actual = 0.0;
                self.seek_pos = 0.0;
            }
            4 => self.siguiente_cancion(),
            _ => {}
        }
    }

    fn cancion_actual_id(&self) -> Option<ObjectId> {
        if let Some(playlist_id) = self.playlist_reproduciendo {
            if self.medias_playlist_id == Some(playlist_id) {
                return self
                    .medias_playlist_actual
                    .get(self.indice_reproduciendo)
                    .map(|(media_id, _)| *media_id);
            }
        }

        if self.rx_media_insertado.is_none() {
            self.ultimo_media_id
        } else {
            None
        }
    }

    fn agregar_cancion_actual_a_lista(&mut self) {
        let Some(playlist_id) = self.playlist_seleccionada else {
            self.abrir_pestana(PanelTab::Playlists);
            self.mensaje_error = Some("Selecciona una lista de reproducción.".into());
            return;
        };
        let Some(media_id) = self.cancion_actual_id() else {
            self.mensaje_error = Some("No hay una canción actual lista para añadir.".into());
            return;
        };
        if self.rx_agregar_a_playlist.is_some() {
            return;
        }
        if self
            .playlists
            .iter()
            .find(|playlist| playlist.id == Some(playlist_id))
            .is_some_and(|playlist| playlist.media_ids.contains(&media_id))
        {
            self.mensaje_error = Some("La canción ya está en esta lista.".into());
            return;
        }

        self.mensaje_error = None;
        self.agregar_a_playlist(playlist_id, media_id);
    }

    fn posicion_actual(&self) -> f64 {
        self.posicion_base
            + self
                .tiempo_inicio_play
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
    }

    fn buscar_posicion(&mut self, posicion: f64) {
        let Some(reproductor) = &self.reproductor else {
            return;
        };
        match reproductor.buscar(posicion) {
            Ok(()) => {
                self.posicion_base = posicion;
                self.seek_pos = posicion;
                if self.tiempo_inicio_play.is_some() {
                    self.tiempo_inicio_play = Some(Instant::now());
                }
            }
            Err(error) => {
                self.mensaje_error = Some(format!("No se pudo cambiar la posición: {error}"));
            }
        }
    }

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

    // ===== Playlist playback =====

    fn cargar_cancion_de_playlist(&mut self, playlist_id: ObjectId, indice: usize) {
        let Some(mongo) = self.mongo.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let p = mongo
                    .obtener_playlist(&playlist_id)
                    .await?
                    .ok_or_else(|| "La lista de reproducción no existe".to_string())?;
                let mid = p.media_ids.get(indice).ok_or_else(|| {
                    format!(
                        "Índice {} fuera de rango (tamaño: {})",
                        indice,
                        p.media_ids.len()
                    )
                })?;
                mongo
                    .obtener_media_por_id(mid)
                    .await?
                    .ok_or_else(|| "Media no existe".to_string())
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_cargar_media_playlist = Some(rx);
    }

    fn poll_cargar_media_playlist(&mut self) {
        let Some(rx) = &self.rx_cargar_media_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(media)) => {
                self.url_input = media.url_original.clone();
                self.iniciar_descarga(OrigenCarga::Local);
                self.rx_cargar_media_playlist = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error al cargar desde la lista: {e}"));
                self.rx_cargar_media_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_cargar_media_playlist = None;
            }
        }
    }

    fn reproducir_playlist(&mut self, playlist_id: ObjectId) {
        self.playlist_reproduciendo = Some(playlist_id);
        self.playlist_seleccionada = Some(playlist_id);
        self.indice_reproduciendo = 0;
        self.cargar_medias_de_playlist(playlist_id);
        self.cargar_cancion_de_playlist(playlist_id, 0);
    }

    /// Genera un índice aleatorio en `[0, total)` sin dependencias externas.
    fn indice_aleatorio(total: usize) -> usize {
        if total == 0 {
            return 0;
        }
        use std::time::{SystemTime, UNIX_EPOCH};
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as usize)
            .unwrap_or(0);
        seed % total
    }

    /// Calcula el siguiente índice según shuffle/repeat.
    /// Devuelve `None` si la reproducción debe detenerse.
    fn indice_siguiente(&self, total: usize) -> Option<usize> {
        if total == 0 {
            return None;
        }
        match self.modo_repeticion {
            ModoRepeticion::UnaSola => Some(self.indice_reproduciendo),
            _ => {
                if self.shuffle {
                    let mut idx = Self::indice_aleatorio(total);
                    if total > 1 && idx == self.indice_reproduciendo {
                        idx = (idx + 1) % total;
                    }
                    Some(idx)
                } else {
                    let next = self.indice_reproduciendo + 1;
                    if next < total {
                        Some(next)
                    } else if self.modo_repeticion == ModoRepeticion::TodaLaLista {
                        Some(0)
                    } else {
                        None
                    }
                }
            }
        }
    }

    fn siguiente_cancion(&mut self) {
        if let Some(pid) = self.playlist_reproduciendo {
            let total = self
                .playlists
                .iter()
                .find(|p| p.id == Some(pid))
                .map(|p| p.media_ids.len())
                .unwrap_or(0);
            if let Some(idx) = self.indice_siguiente(total) {
                self.indice_reproduciendo = idx;
                self.cargar_cancion_de_playlist(pid, idx);
            }
        }
    }

    fn anterior_cancion(&mut self) {
        if let Some(pid) = self.playlist_reproduciendo {
            if self.indice_reproduciendo > 0 {
                self.indice_reproduciendo -= 1;
            }
            self.cargar_cancion_de_playlist(pid, self.indice_reproduciendo);
        }
    }

    fn salir_de_playlist(&mut self) {
        self.playlist_reproduciendo = None;
        self.indice_reproduciendo = 0;
        self.url_input.clear();
        if let Some(rep) = &self.reproductor {
            rep.detener();
        }
        self.estado = EstadoReproduccion::Inactivo;
        self.posicion_base = 0.0;
        self.tiempo_inicio_play = None;
        self.duracion_actual = 0.0;
        self.seek_pos = 0.0;
    }

    // ===== UI Playlists =====

    fn ui_playlists(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("NUEVA LISTA").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.add_sized(
            egui::vec2(ui.available_width(), 21.0),
            egui::TextEdit::singleline(&mut self.nueva_playlist_nombre)
                .hint_text("Nombre de la lista"),
        );
        ui.horizontal(|ui| {
            let desc_width = (ui.available_width() - 52.0).max(80.0);
            ui.add_sized(
                egui::vec2(desc_width, 21.0),
                egui::TextEdit::singleline(&mut self.nueva_playlist_desc).hint_text("Descripción"),
            );
            let ok =
                !self.nueva_playlist_nombre.trim().is_empty() && self.rx_crear_playlist.is_none();
            if ui.add_enabled(ok, egui::Button::new("CREAR")).clicked() {
                self.crear_playlist();
            }
            if self.rx_crear_playlist.is_some() {
                ui.spinner();
            }
        });

        if self.playlists.is_empty() {
            ui.label("NO HAY LISTAS");
        } else {
            let clon = self.playlists.clone();
            for p in &clon {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let title = p.nombre.chars().take(14).collect::<String>();
                        ui.label(
                            egui::RichText::new(format!("{:02} canciones - {}", p.media_ids.len(), title))
                                .color(egui::Color32::from_rgb(201, 193, 193)),
                        );
                    });
                    ui.horizontal(|ui| {
                        let sel = self.playlist_seleccionada == p.id;
                        if ui.selectable_label(sel, "ELEGIR").clicked() {
                            self.playlist_seleccionada = p.id;
                            if let Some(id) = p.id {
                                self.cargar_medias_de_playlist(id);
                            }
                        }
                        if ui.button("REPROD.").clicked() {
                            if let Some(id) = p.id {
                                self.reproducir_playlist(id);
                            }
                        }
                        if ui.button("BORRAR").clicked() {
                            if let Some(id) = p.id {
                                self.eliminar_playlist(id);
                            }
                        }
                    });
                });
                ui.separator();
            }
        }

        match (self.playlist_seleccionada, self.cancion_actual_id()) {
            (Some(pid), Some(_)) => {
                let nom = self
                    .playlists
                    .iter()
                    .find(|p| p.id == Some(pid))
                    .map(|p| p.nombre.clone())
                    .unwrap_or_default();
                if ui
                    .button(format!(
                        "AÑADIR ACTUAL A {}",
                        nom.chars().take(12).collect::<String>()
                    ))
                    .clicked()
                {
                    self.agregar_cancion_actual_a_lista();
                }
            }
            (None, _) => {
                ui.label("SELECCIONA UNA LISTA PARA AÑADIR");
            }
            (_, None) => {
                ui.label("REPRODUCE UNA CANCIÓN PARA AÑADIRLA");
            }
        }

        ui.separator();
        ui.label(
            egui::RichText::new("AÑADIR POR URL").color(egui::Color32::from_rgb(220, 48, 54)),
        );
        ui.horizontal(|ui| {
            let url_width = (ui.available_width() - 54.0).max(80.0);
            ui.add_sized(
                egui::vec2(url_width, 21.0),
                egui::TextEdit::singleline(&mut self.nueva_url_playlist).hint_text("https://..."),
            );
            let ok = !self.nueva_url_playlist.trim().is_empty()
                && self.playlist_seleccionada.is_some()
                && self.rx_agregar_por_url.is_none()
                && self.binarios_listos;
            if ui.add_enabled(ok, egui::Button::new("AÑADIR")).clicked() {
                if let Some(pid) = self.playlist_seleccionada {
                    let url = self.nueva_url_playlist.trim().to_string();
                    self.agregar_a_playlist_por_url(pid, url);
                }
            }
            if self.rx_agregar_por_url.is_some() {
                ui.spinner();
            }
        });

        // ---- Listado de canciones con botón de eliminar ----
        if let Some(pid) = self.playlist_seleccionada {
            ui.separator();
            ui.label(
                egui::RichText::new("CANCIONES EN ESTA LISTA")
                    .color(egui::Color32::from_rgb(220, 48, 54)),
            );
            if self.rx_medias_playlist.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cargando canciones...");
                });
            } else if self.medias_playlist_actual.is_empty() {
                ui.label("VACÍA");
            } else {
                let items = self.medias_playlist_actual.clone();
                for (mid, titulo) in &items {
                    egui::Frame::new()
                        .fill(egui::Color32::BLACK)
                        .stroke(egui::Stroke::new(
                            1.0,
                            egui::Color32::from_rgb(48, 24, 27),
                        ))
                        .corner_radius(egui::CornerRadius::ZERO)
                        .inner_margin(egui::Margin::symmetric(3, 1))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let t: String = titulo.chars().take(24).collect();
                                ui.label(
                                    egui::RichText::new(t)
                                        .color(egui::Color32::from_rgb(220, 48, 54)),
                                );
                                let puede_quitar = self.rx_quitar_de_playlist.is_none();
                                if ui
                                    .add_enabled(puede_quitar, egui::Button::new("X"))
                                    .on_hover_text("Eliminar de la lista")
                                    .clicked()
                                {
                                    self.quitar_de_playlist(pid, *mid);
                                }
                            });
                        });
                }
            }
        }
    }

    // ===== UI Sesiones existentes =====

    fn ui_sesiones_existentes(&mut self, ui: &mut egui::Ui) {
        if self.mis_sesiones.is_empty() {
            ui.label("NO HAY SESIONES ACTIVAS");
            return;
        }
        let clon = self.mis_sesiones.clone();
        for s in &clon {
            ui.horizontal(|ui| {
                let rol = if Some(s.host_id) == self.usuario_id {
                    "ANFITRIÓN"
                } else {
                    "INVITADO"
                };
                let corta = s.id.to_string().chars().take(8).collect::<String>();
                let activa = self.session_id_actual == Some(s.id);
                let etiqueta = if activa {
                    egui::RichText::new(format!("● [{}] {}...", rol, corta))
                        .color(egui::Color32::from_rgb(220, 48, 54))
                } else {
                    egui::RichText::new(format!("○ [{}] {}...", rol, corta))
                };
                ui.label(etiqueta);
                if !activa && ui.button("UNIRSE").clicked() {
                    let es_host = Some(s.host_id) == self.usuario_id;
                    self.conectar_al_ws(s.id, es_host);
                }
            });
        }
    }

    // ===== Escucha compartida =====

    fn ui_escucha_compartida(&mut self, ui: &mut egui::Ui) {
        match self.session_id_actual {
            Some(id) => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("SESIÓN").color(egui::Color32::from_rgb(220, 48, 54)),
                    );
                    ui.label(
                        egui::RichText::new(id.to_string()).font(egui::FontId::proportional(11.0)),
                    );
                });
                ui.horizontal(|ui| {
                    let txt = match self.estado_ws {
                        EstadoWs::Conectado => egui::RichText::new("CONECTADO")
                            .color(egui::Color32::from_rgb(220, 48, 54)),
                        EstadoWs::Conectando => egui::RichText::new("CONECTANDO...")
                            .color(egui::Color32::from_rgb(220, 48, 54)),
                        EstadoWs::Desconectado => {
                            egui::RichText::new("DESCONECTADO").color(egui::Color32::GRAY)
                        }
                    };
                    ui.label(txt);
                    if self.estado_ws != EstadoWs::Desconectado && ui.button("DESCONECTAR").clicked()
                    {
                        self.desconectar_ws();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("INVITAR");
                    let width = (ui.available_width() - 54.0).max(80.0);
                    ui.add_sized(
                        egui::vec2(width, 21.0),
                        egui::TextEdit::singleline(&mut self.guest_username_input)
                            .hint_text("Nombre de usuario"),
                    );
                    let ok = !self.guest_username_input.trim().is_empty()
                        && self.rx_invitar_guest.is_none();
                    if ui.add_enabled(ok, egui::Button::new("ENVIAR")).clicked() {
                        self.invitar_guest();
                    }
                });
            }
            None => {
                let hay = self.playlist_seleccionada.is_some();
                ui.horizontal(|ui| {
                    let txt = if hay {
                        "CREAR SESIÓN"
                    } else {
                        "SELECCIONA UNA LISTA"
                    };
                    if ui.add_enabled(hay, egui::Button::new(txt)).clicked() {
                        self.crear_sesion();
                    }
                    if self.rx_crear_sesion.is_some() {
                        ui.spinner();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("ID DE SESIÓN");
                    let width = (ui.available_width() - 52.0).max(80.0);
                    ui.add_sized(
                        egui::vec2(width, 21.0),
                        egui::TextEdit::singleline(&mut self.session_id_input).hint_text("UUID"),
                    );
                    let ok = Uuid::parse_str(self.session_id_input.trim()).is_ok();
                    if ui.add_enabled(ok, egui::Button::new("UNIRSE")).clicked() {
                        if let Ok(id) = Uuid::parse_str(self.session_id_input.trim()) {
                            self.conectar_al_ws(id, false);
                        }
                    }
                });
            }
        }
    }

    // ===== Polling de sesiones =====

    fn poll_sesiones_periodico(&mut self) {
        if self.estado_usuario != EstadoUsuario::Identificado {
            return;
        }
        if self.rx_listar_sesiones.is_some() {
            return;
        }
        let Some(sb) = self.supabase.clone() else { return };
        let Some(uid) = self.usuario_id else { return };
        let ahora = Instant::now();
        let debe = self
            .ultimo_poll_sesiones
            .map_or(true, |t| ahora.duration_since(t) >= Duration::from_secs(3));
        if !debe {
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let sesiones = sb.listar_sesiones_usuario(uid).await?;
                let invs = sb.listar_invitaciones_pendientes(uid).await?;
                Ok::<(Vec<SharedSession>, Vec<SharedSession>), String>((sesiones, invs))
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_listar_sesiones = Some(rx);
        self.ultimo_poll_sesiones = Some(ahora);
    }

    fn poll_sesiones_resultado(&mut self) {
        let Some(rx) = &self.rx_listar_sesiones else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok((s, i))) => {
                self.mis_sesiones = s;
                self.invitaciones_pendientes = i;
                self.rx_listar_sesiones = None;
            }
            Ok(Err(e)) => {
                eprintln!("Poll sesiones: {e}");
                self.rx_listar_sesiones = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_listar_sesiones = None;
            }
        }
    }

    fn aceptar_invitacion(&mut self, session_id: Uuid) {
        let Some(sb) = self.supabase.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = sb.aceptar_invitacion(session_id).await.map(|_| session_id);
            let _ = tx.send(r);
        });
        self.rx_aceptar_invitacion = Some(rx);
    }

    fn poll_aceptar_invitacion(&mut self) {
        let Some(rx) = &self.rx_aceptar_invitacion else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(sid)) => {
                self.invitaciones_pendientes.retain(|i| i.id != sid);
                self.rx_aceptar_invitacion = None;
                self.conectar_al_ws(sid, false);
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error aceptando: {e}"));
                self.rx_aceptar_invitacion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_aceptar_invitacion = None;
            }
        }
    }

    fn rechazar_invitacion(&mut self, session_id: Uuid) {
        let Some(sb) = self.supabase.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = sb.rechazar_invitacion(session_id).await.map(|_| session_id);
            let _ = tx.send(r);
        });
        self.rx_rechazar_invitacion = Some(rx);
    }

    fn poll_rechazar_invitacion(&mut self) {
        let Some(rx) = &self.rx_rechazar_invitacion else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(sid)) => {
                self.invitaciones_pendientes.retain(|i| i.id != sid);
                self.rx_rechazar_invitacion = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error rechazando: {e}"));
                self.rx_rechazar_invitacion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_rechazar_invitacion = None;
            }
        }
    }

    // ===== Polls de descarga y WS =====

    fn iniciar_descarga(&mut self, origen: OrigenCarga) {
        let url = self.url_input.clone();
        let binarios = match &self.binarios {
            Some(b) => b.clone(),
            None => {
                self.mensaje_error = Some("Binarios no listos.".into());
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
        self.ultimo_media_id = None;
        self.posicion_base = 0.0;
        self.tiempo_inicio_play = None;
        self.seek_pos = 0.0;
    }

    fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok((audio, origen))) => {
                    self.titulo_actual = Some(audio.titulo.clone());
                    if let Some(rep) = &self.reproductor {
                        match rep.reproducir(&audio.bytes) {
                            Ok(_) => {
                                self.estado = EstadoReproduccion::Reproduciendo;
                                self.tiempo_inicio_play = Some(Instant::now());
                                self.duracion_actual = audio.duracion_segundos.unwrap_or(0) as f64;
                                self.posicion_base = 0.0;
                                self.seek_pos = 0.0;
                                println!("🎵 Reproduciendo: {}", audio.titulo);
                            }
                            Err(e) => {
                                self.mensaje_error = Some(e);
                                self.estado = EstadoReproduccion::Inactivo;
                            }
                        }
                    }

                    if matches!(origen, OrigenCarga::Remoto) {
                        if let Some((pos, play)) = self.pending_seek.take() {
                            self.buscar_posicion(pos);
                            if let Some(rep) = &self.reproductor {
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
                    self.rx_descarga = None;
                }
            }
        }

        // Detección de fin de canción con auto-avance según shuffle/repeat.
        if let Some(rep) = &self.reproductor {
            if self.estado == EstadoReproduccion::Reproduciendo && rep.esta_vacio() {
                self.posicion_base = 0.0;
                self.tiempo_inicio_play = None;
                self.estado = EstadoReproduccion::Inactivo;

                let mut avanzado = false;
                if let Some(pid) = self.playlist_reproduciendo {
                    let total = self
                        .playlists
                        .iter()
                        .find(|p| p.id == Some(pid))
                        .map(|p| p.media_ids.len())
                        .unwrap_or(0);
                    if let Some(idx) = self.indice_siguiente(total) {
                        self.indice_reproduciendo = idx;
                        self.cargar_cancion_de_playlist(pid, idx);
                        avanzado = true;
                    }
                }

                if !avanzado {
                    self.playlist_reproduciendo = None;
                    self.indice_reproduciendo = 0;
                }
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
                    self.buscar_posicion(posicion_segundos);
                }
                EventoControl::TrackChange { url } => {
                    println!("🎵 Cambio de pista remoto: {url}");
                    self.url_input = url;
                    self.pending_seek = Some((0.0, true));
                    self.iniciar_descarga(OrigenCarga::Remoto);
                }
                EventoControl::SyncState {
                    url,
                    position_seconds,
                    is_playing,
                } => {
                    let misma = url
                        .as_ref()
                        .map(|u| u == self.url_input.trim())
                        .unwrap_or(false);
                    if !misma {
                        if let Some(u) = url {
                            self.url_input = u;
                            self.pending_seek = Some((position_seconds, is_playing));
                            self.iniciar_descarga(OrigenCarga::Remoto);
                        }
                    } else {
                        let drift = (self.posicion_actual() - position_seconds).abs();
                        if drift > 1.0 {
                            self.buscar_posicion(position_seconds);
                        }
                        if let Some(rep) = &self.reproductor {
                            if is_playing && self.estado != EstadoReproduccion::Reproduciendo {
                                rep.reanudar();
                                self.tiempo_inicio_play = Some(Instant::now());
                                self.estado = EstadoReproduccion::Reproduciendo;
                            } else if !is_playing && self.estado == EstadoReproduccion::Reproduciendo
                            {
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
        let (Some(c), Some(id)) = (&self.cliente_ws, self.usuario_id) else {
            return;
        };
        c.enviar(id, evento);
    }

    fn crear_sesion(&mut self) {
        let Some(sb) = self.supabase.clone() else { return };
        let Some(host_id) = self.usuario_id else { return };
        let Some(pid) = self.playlist_seleccionada else {
            self.mensaje_error = Some("Selecciona una lista de reproducción.".into());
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
        match rx.try_recv() {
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
            Err(TryRecvError::Disconnected) => {
                self.rx_crear_sesion = None;
            }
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
        match rx.try_recv() {
            Ok(Ok((cliente, rx_recv))) => {
                println!("🔌 Conectado al WebSocket");
                self.cliente_ws = Some(cliente);
                self.rx_ws = Some(rx_recv);
                self.estado_ws = EstadoWs::Conectado;
                self.rx_conexion_ws = None;
                if self.es_host {
                    let url = if self.url_input.trim().is_empty() {
                        None
                    } else {
                        Some(self.url_input.clone())
                    };
                    self.enviar_evento_ws(EventoControl::SyncState {
                        url,
                        position_seconds: self.posicion_actual(),
                        is_playing: self.estado == EstadoReproduccion::Reproduciendo,
                    });
                }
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
        if username.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let user = sb
                    .buscar_usuario_por_username(&username)
                    .await?
                    .ok_or_else(|| format!("Usuario '{username}' no existe"))?;
                sb.asignar_guest(sid, user.id).await
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_invitar_guest = Some(rx);
    }

    fn poll_invitar_guest(&mut self) {
        let Some(rx) = &self.rx_invitar_guest else { return };
        match rx.try_recv() {
            Ok(Ok(())) => {
                println!("✅ Invitación enviada");
                self.guest_username_input.clear();
                self.rx_invitar_guest = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_invitar_guest = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_invitar_guest = None;
            }
        }
    }

    fn identificarme(&mut self) {
        let Some(sb) = self.supabase.clone() else { return };
        let username = self.username_input.trim().to_string();
        if username.is_empty() {
            return;
        }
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
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_usuario = Some(rx);
        self.estado_usuario = EstadoUsuario::Registrando;
    }

    fn crear_playlist(&mut self) {
        let Some(mongo) = self.mongo.clone() else { return };
        let nombre = self.nueva_playlist_nombre.trim().to_string();
        let desc = self.nueva_playlist_desc.trim().to_string();
        if nombre.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let p = Playlist {
                id: None,
                nombre,
                descripcion: desc,
                media_ids: vec![],
                creada_en: mongodb::bson::DateTime::now(),
            };
            let _ = tx.send(mongo.insertar_playlist(p).await);
        });
        self.rx_crear_playlist = Some(rx);
    }

    fn poll_crear_playlist(&mut self) {
        let Some(rx) = &self.rx_crear_playlist else { return };
        match rx.try_recv() {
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
            Err(TryRecvError::Disconnected) => {
                self.rx_crear_playlist = None;
            }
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
        match rx.try_recv() {
            Ok(Ok(ps)) => {
                self.playlists = ps;
                self.rx_playlists = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_playlists = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_playlists = None;
            }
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
        let Some(rx) = &self.rx_agregar_a_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                self.rx_agregar_a_playlist = None;
                self.cargar_playlists();
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_agregar_a_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_agregar_a_playlist = None;
            }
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
        let Some(rx) = &self.rx_eliminar_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                if self.playlist_reproduciendo == self.playlist_seleccionada {
                    self.salir_de_playlist();
                }
                self.playlist_seleccionada = None;
                self.medias_playlist_actual.clear();
                self.medias_playlist_id = None;
                self.rx_eliminar_playlist = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_eliminar_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_eliminar_playlist = None;
            }
        }
    }

    fn poll_media_insertado(&mut self) {
        let Some(rx) = &self.rx_media_insertado else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(id)) => {
                self.ultimo_media_id = Some(id);
                self.rx_media_insertado = None;
            }
            Ok(Err(e)) => {
                eprintln!("Error guardando media: {e}");
                self.rx_media_insertado = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_media_insertado = None;
            }
        }
    }

    fn agregar_a_playlist_por_url(&mut self, pid: ObjectId, url: String) {
        let Some(mongo) = self.mongo.clone() else { return };
        let Some(binarios) = self.binarios.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let r = (|| -> Result<ObjectId, String> {
                let (titulo, duracion) = obtener_metadatos(&url, &binarios)?;
                crate::runtime().block_on(async {
                    let item = MediaItem {
                        id: None,
                        titulo,
                        url_original: url,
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
        let Some(rx) = &self.rx_agregar_por_url else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(_)) => {
                println!("✅ Canción añadida por URL");
                self.nueva_url_playlist.clear();
                self.rx_agregar_por_url = None;
                self.cargar_playlists();
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_agregar_por_url = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_agregar_por_url = None;
            }
        }
    }

    // ===== Canciones de una playlist y eliminación individual =====

    fn cargar_medias_de_playlist(&mut self, playlist_id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        self.medias_playlist_id = Some(playlist_id);
        self.medias_playlist_actual.clear();
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let p = mongo
                    .obtener_playlist(&playlist_id)
                    .await?
                    .ok_or_else(|| "La lista de reproducción no existe".to_string())?;
                let mut items: Vec<(ObjectId, String)> = Vec::with_capacity(p.media_ids.len());
                for mid in &p.media_ids {
                    match mongo.obtener_media_por_id(mid).await? {
                        Some(m) => items.push((*mid, m.titulo)),
                        None => items.push((*mid, "(desconocido)".to_string())),
                    }
                }
                Ok::<Vec<(ObjectId, String)>, String>(items)
            }
            .await;
            let _ = tx.send((playlist_id, r));
        });
        self.rx_medias_playlist = Some(rx);
    }

    fn poll_medias_playlist(&mut self) {
        let Some(rx) = &self.rx_medias_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok((playlist_id, Ok(items))) => {
                if self.medias_playlist_id == Some(playlist_id) {
                    self.medias_playlist_actual = items;
                }
                self.rx_medias_playlist = None;
            }
            Ok((playlist_id, Err(e))) => {
                if self.medias_playlist_id == Some(playlist_id) {
                    self.mensaje_error = Some(format!("Error cargando canciones: {e}"));
                }
                self.rx_medias_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_medias_playlist = None;
            }
        }
    }

    fn quitar_de_playlist(&mut self, playlist_id: ObjectId, media_id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else { return };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.quitar_media_de_playlist(&playlist_id, &media_id).await);
        });
        self.rx_quitar_de_playlist = Some(rx);
    }

    fn poll_quitar_de_playlist(&mut self) {
        let Some(rx) = &self.rx_quitar_de_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                self.rx_quitar_de_playlist = None;
                self.cargar_playlists();
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error eliminando canción: {e}"));
                self.rx_quitar_de_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_quitar_de_playlist = None;
            }
        }
    }

    // Polls de setup
    fn poll_setup(&mut self) {
        let Some(rx) = &self.rx_setup else { return };
        match rx.try_recv() {
            Ok(Ok(r)) => {
                self.binarios = Some(r);
                self.binarios_listos = true;
                self.rx_setup = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_setup = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_setup = None;
            }
        }
    }

    fn poll_mongo(&mut self) {
        let Some(rx) = &self.rx_mongo else { return };
        match rx.try_recv() {
            Ok(Ok(c)) => {
                self.mongo = Some(c);
                self.mongo_listo = true;
                self.rx_mongo = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_mongo = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_mongo = None;
            }
        }
    }

    fn poll_supabase(&mut self) {
        let Some(rx) = &self.rx_supabase else { return };
        match rx.try_recv() {
            Ok(Ok(c)) => {
                self.supabase = Some(c);
                self.supabase_listo = true;
                self.rx_supabase = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_supabase = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_supabase = None;
            }
        }
    }

    fn poll_usuario(&mut self) {
        let Some(rx) = &self.rx_usuario else { return };
        match rx.try_recv() {
            Ok(Ok(id)) => {
                self.usuario_id = Some(id);
                self.estado_usuario = EstadoUsuario::Identificado;
                self.rx_usuario = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.estado_usuario = EstadoUsuario::SinIdentificar;
                self.rx_usuario = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.estado_usuario = EstadoUsuario::SinIdentificar;
                self.rx_usuario = None;
            }
        }
    }
}

fn format_tiempo(segundos: f64) -> String {
    let total = segundos.max(0.0) as u64;
    format!("{:02}  {:02}", total / 60, total % 60)
}
fn format_tiempo_points(segundos: f64) -> String {
    let total = segundos.max(0.0) as u64;
    format!("{:02} : {:02}", total / 60, total % 60)
}
fn id_corto(id: Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

fn escala_responsiva(size: egui::Vec2, skin_height: f32) -> f32 {
    ((size.x - FRAME_WIDTH) / SKIN_WIDTH)
        .min((size.y - FRAME_HEIGHT) / skin_height)
        .clamp(0.75, 2.0)
}

fn actualizar_zoom_responsivo(ctx: &egui::Context, panel_abierto: bool) {
    let zoom_actual = ctx.zoom_factor();
    let size_sin_zoom = ctx.content_rect().size() * zoom_actual;
    let panel_height = if panel_abierto {
        SKIN_HEIGHT
    } else {
        PLAYER_HEIGHT
    };
    let zoom_objetivo = escala_responsiva(size_sin_zoom, panel_height);
    if (zoom_objetivo - zoom_actual).abs() > 0.01 {
        ctx.set_zoom_factor(zoom_objetivo);
    }
}

pub(crate) fn configurar_fuente_times_new_roman(ctx: &egui::Context) -> Result<(), String> {
    let windows_dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let font_path = windows_dir.join("Fonts").join("times.ttf");
    let font_bytes = std::fs::read(&font_path).map_err(|error| {
        format!(
            "No se pudo leer Times New Roman en {}: {error}",
            font_path.display()
        )
    })?;

    let font_name = "times_new_roman".to_string();
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        font_name.clone(),
        std::sync::Arc::new(egui::FontData::from_owned(font_bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let family_fonts = fonts
            .families
            .get_mut(&family)
            .ok_or_else(|| format!("No está configurada la familia de fuentes {family:?}"))?;
        family_fonts.retain(|name| name != &font_name);
        family_fonts.insert(0, font_name.clone());
    }

    ctx.set_fonts(fonts);
    Ok(())
}

fn configurar_visuales_gothamp(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = egui::Color32::BLACK;
    visuals.window_corner_radius = egui::CornerRadius::ZERO;
    visuals.panel_fill = egui::Color32::BLACK;
    visuals.extreme_bg_color = egui::Color32::BLACK;
    visuals.faint_bg_color = egui::Color32::from_rgb(47, 47, 49);
    visuals.override_text_color = Some(egui::Color32::from_rgb(128, 0, 0));
    visuals.selection.bg_fill = egui::Color32::from_rgb(84, 84, 86);
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(165, 165, 165));
    visuals.widgets.noninteractive.bg_fill = egui::Color32::BLACK;
    visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(128, 0, 0));
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(47, 47, 49);
    visuals.widgets.inactive.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 48, 54));
    visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 22, 28));
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(84, 84, 86);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 48, 54));
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(84, 84, 86);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.active.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 48, 54));
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.active.corner_radius = egui::CornerRadius::ZERO;
    ctx.set_visuals(visuals);
    ctx.style_mut_of(ctx.theme(), |style| {
        style.override_font_id = Some(egui::FontId::proportional(11.0));
        style.spacing.item_spacing = egui::vec2(4.0, 3.0);
        style.spacing.button_padding = egui::vec2(4.0, 2.0);
        style.spacing.interact_size.y = 18.0;
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(47, 47, 49);
        style.visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    });
}

fn decodificar_bmp(bytes: &[u8], negro_transparente: bool) -> Result<egui::ColorImage, String> {
    if bytes.len() < 54 || bytes.get(0..2) != Some(b"BM") {
        return Err("Cabecera BMP no válida".to_string());
    }

    let leer_u16 = |offset| {
        bytes
            .get(offset..offset + 2)
            .map(|slice| u16::from_le_bytes([slice[0], slice[1]]))
            .ok_or_else(|| "Cabecera BMP incompleta".to_string())
    };
    let leer_u32 = |offset| {
        bytes
            .get(offset..offset + 4)
            .map(|slice| u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
            .ok_or_else(|| "Cabecera BMP incompleta".to_string())
    };
    let leer_i32 = |offset| {
        bytes
            .get(offset..offset + 4)
            .map(|slice| i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
            .ok_or_else(|| "Cabecera BMP incompleta".to_string())
    };

    let pixel_offset = leer_u32(10)? as usize;
    let width = leer_i32(18)?;
    let signed_height = leer_i32(22)?;
    let bits_per_pixel = leer_u16(28)?;
    let compression = leer_u32(30)?;
    if width <= 0 || signed_height == 0 || bits_per_pixel != 24 || compression != 0 {
        return Err("Formato BMP no compatible (se requiere BMP RGB de 24 bits)".to_string());
    }

    let width = width as usize;
    let height = signed_height.unsigned_abs() as usize;
    let row_stride = width
        .checked_mul(3)
        .and_then(|row| row.checked_add(3))
        .map(|row| row & !3)
        .ok_or_else(|| "Dimensiones BMP demasiado grandes".to_string())?;
    row_stride
        .checked_mul(height)
        .and_then(|size| pixel_offset.checked_add(size))
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| "Datos de píxeles BMP incompletos".to_string())?;
    let rgba_capacity = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "Dimensiones BMP demasiado grandes".to_string())?;
    let mut rgba = Vec::with_capacity(rgba_capacity);

    for y in 0..height {
        let source_y = if signed_height > 0 {
            height - 1 - y
        } else {
            y
        };
        let row_start = pixel_offset + source_y * row_stride;
        for x in 0..width {
            let pixel = row_start + x * 3;
            let blue = bytes[pixel];
            let green = bytes[pixel + 1];
            let red = bytes[pixel + 2];
            let alpha = if negro_transparente && red == 0 && green == 0 && blue == 0 {
                0
            } else {
                255
            };
            rgba.extend_from_slice(&[red, green, blue, alpha]);
        }
    }

    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [width, height],
        &rgba,
    ))
}

#[cfg(test)]
mod skin_tests {
    use super::{
        configurar_fuente_times_new_roman, decodificar_bmp, escala_responsiva, id_corto,
        siguiente_estado_pestana, PanelTab, PLAYER_HEIGHT, SKIN_HEIGHT,
    };

    #[test]
    fn panel_tabs_open_switch_and_collapse() {
        let (tab, abierta) =
            siguiente_estado_pestana(PanelTab::Reproduccion, false, PanelTab::Playlists);
        assert!(tab == PanelTab::Playlists);
        assert!(abierta);

        let (tab, abierta) = siguiente_estado_pestana(tab, abierta, PanelTab::Playlists);
        assert!(tab == PanelTab::Playlists);
        assert!(!abierta);

        let (tab, abierta) = siguiente_estado_pestana(tab, abierta, PanelTab::Cuenta);
        assert!(tab == PanelTab::Cuenta);
        assert!(abierta);
    }

    #[test]
    fn gothamp_player_and_button_bitmaps_decode() {
        let main = decodificar_bmp(include_bytes!("../assets/gothamp/main.bmp"), false).unwrap();
        let buttons = decodificar_bmp(include_bytes!("../assets/gothamp/cbuttons.bmp"), true).unwrap();
        let playlist = decodificar_bmp(include_bytes!("../assets/gothamp/pledit.bmp"), false).unwrap();

        assert_eq!(main.size, [275, 116]);
        assert_eq!(buttons.size, [133, 36]);
        assert_eq!(playlist.size, [280, 257]);
        assert!(buttons.pixels.iter().any(|color| color.a() == 0));
    }

    #[test]
    fn account_id_is_shortened_to_eight_characters() {
        let id = uuid::Uuid::parse_str("12345678-9abc-def0-1234-56789abcdef0").unwrap();
        assert_eq!(id_corto(id), "12345678");
    }

    #[test]
    fn responsive_zoom_fits_the_skin_and_caps_extremes() {
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(306.0, 542.0), SKIN_HEIGHT),
            1.0
        );
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(1920.0, 1082.0), SKIN_HEIGHT),
            2.0
        );
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(236.0, 407.0), SKIN_HEIGHT),
            0.75
        );
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(306.0, 118.0), PLAYER_HEIGHT),
            1.0
        );
        assert!(
            (escala_responsiva(
                eframe::egui::vec2(306.0 * 1.3, 118.0 * 1.3),
                PLAYER_HEIGHT
            ) - 1.3)
                .abs()
                < 0.01
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn times_new_roman_loads_from_windows_fonts() {
        let ctx = eframe::egui::Context::default();
        configurar_fuente_times_new_roman(&ctx).unwrap();
    }
}