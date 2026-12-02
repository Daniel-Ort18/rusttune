// ===== Servidor WebSocket y estado compartido =====
use axum::{
    extract::{
        ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    response::Response,
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::client::{EventoControl, MensajeWs};

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct EstadoSesionCache {
    url: Option<String>,
    position_seconds: f64,
    is_playing: bool,
}

#[derive(Clone)]
pub struct ServerState {
    canales: Arc<Mutex<HashMap<Uuid, broadcast::Sender<Utf8Bytes>>>>,
    cache: Arc<Mutex<HashMap<Uuid, EstadoSesionCache>>>,
}

impl ServerState {
    /// Inicializa los canales y cachés de sesiones.
    pub fn nuevo() -> Self {
        Self {
            canales: Arc::new(Mutex::new(HashMap::new())),
            cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Obtiene el canal de una sesión o lo crea si aún no existe.
    fn obtener_o_crear_canal(&self, session_id: Uuid) -> broadcast::Sender<Utf8Bytes> {
        let mut canales = self.canales.lock().unwrap();
        canales
            .entry(session_id)
            .or_insert_with(|| broadcast::channel(100).0)
            .clone()
    }

    /// Elimina los datos de una sesión cuando todos sus clientes salen.
    fn limpiar_si_vacio(&self, session_id: Uuid, canal: &broadcast::Sender<Utf8Bytes>) {
        if canal.receiver_count() == 0 {
            self.canales.lock().unwrap().remove(&session_id);
            self.cache.lock().unwrap().remove(&session_id);
        }
    }
}

/// Inicia el servidor HTTP y registra la ruta WebSocket.
pub async fn iniciar_servidor(puerto: u16) -> Result<(), String> {
    let state = ServerState::nuevo();
    let app = Router::new()
        .route("/ws/{session_id}", get(ws_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{puerto}"))
        .await
        .map_err(|e| format!("No se pudo enlazar el puerto {puerto}: {e}"))?;

    println!("🔌 Servidor WebSocket escuchando en el puerto {puerto}");
    axum::serve(listener, app)
        .await
        .map_err(|e| format!("Error en el servidor WebSocket: {e}"))?;
    Ok(())
}

/// Actualiza la conexión WebSocket con su identificador y estado compartido.
async fn ws_handler(
    ws: WebSocketUpgrade,
    Path(session_id): Path<Uuid>,
    State(state): State<ServerState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, session_id, state))
}

/// Sincroniza el estado inicial y retransmite eventos entre clientes.
async fn handle_socket(socket: WebSocket, session_id: Uuid, state: ServerState) {
    let (mut sender, mut receiver) = socket.split();
    let canal = state.obtener_o_crear_canal(session_id);
    let mut rx = canal.subscribe();

    println!("🔗 Cliente conectado a la sesión {session_id}");

    // ===== Sincronización inicial del cliente entrante =====
    let estado = {
        let cache = state.cache.lock().unwrap();
        cache.get(&session_id).cloned().unwrap_or_default()
    };
    let inicial = MensajeWs {
        sender_id: Uuid::nil(),
        evento: EventoControl::SyncState {
            url: estado.url,
            position_seconds: estado.position_seconds,
            is_playing: estado.is_playing,
        },
    };
    if let Ok(json) = serde_json::to_string(&inicial) {
        let _ = sender.send(Message::Text(json.into())).await;
    }

    let mut send_task = tokio::spawn(async move {
        while let Ok(texto) = rx.recv().await {
            if sender.send(Message::Text(texto)).await.is_err() {
                break;
            }
        }
    });

    let cache_clone = state.cache.clone();
    let tx = canal.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if let Message::Text(texto) = msg {
                // Actualiza la caché para sincronizar a quienes se conecten después.
                if let Ok(mensaje) = serde_json::from_str::<MensajeWs>(&texto) {
                    let mut cache = cache_clone.lock().unwrap();
                    let estado = cache.entry(session_id).or_default();
                    match &mensaje.evento {
                        EventoControl::Play { posicion_segundos } => {
                            estado.is_playing = true;
                            estado.position_seconds = *posicion_segundos;
                        }
                        EventoControl::Pause { posicion_segundos } => {
                            estado.is_playing = false;
                            estado.position_seconds = *posicion_segundos;
                        }
                        EventoControl::Seek { posicion_segundos } => {
                            estado.position_seconds = *posicion_segundos;
                        }
                        EventoControl::TrackChange { url } => {
                            estado.url = Some(url.clone());
                            estado.position_seconds = 0.0;
                            estado.is_playing = true;
                        }
                        EventoControl::SyncState {
                            url,
                            position_seconds,
                            is_playing,
                        } => {
                            if url.is_some() {
                                estado.url = url.clone();
                            }
                            estado.position_seconds = *position_seconds;
                            estado.is_playing = *is_playing;
                        }
                    }
                }
                let _ = tx.send(texto);
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    state.limpiar_si_vacio(session_id, &canal);
    println!("🔌 Cliente desconectado de la sesión {session_id}");
}