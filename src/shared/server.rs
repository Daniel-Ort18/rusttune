// src/shared/server.rs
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

/// Estado compartido del servidor: un canal de broadcast por cada sesión activa.
#[derive(Clone)]
pub struct ServerState {
    /// `session_id` -> emisor del canal de broadcast de esa sesión.
    canales: Arc<Mutex<HashMap<Uuid, broadcast::Sender<Utf8Bytes>>>>,
}

impl ServerState {
    pub fn nuevo() -> Self {
        Self {
            canales: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Devuelve (o crea) el emisor de broadcast para una sesión.
    fn obtener_o_crear_canal(&self, session_id: Uuid) -> broadcast::Sender<Utf8Bytes> {
        let mut canales = self.canales.lock().unwrap();
        canales
            .entry(session_id)
            .or_insert_with(|| {
                // Capacidad del buffer: 100 mensajes. Si un cliente se atrasa
                // más de eso, se perderán mensajes para él (comportamiento
                // aceptable para sincronización de reproducción).
                broadcast::channel(100).0
            })
            .clone()
    }

    /// Elimina el canal de una sesión cuando ya no hay clientes.
    fn limpiar_si_vacio(&self, session_id: Uuid, canal: &broadcast::Sender<Utf8Bytes>) {
        if canal.receiver_count() == 0 {
            let mut canales = self.canales.lock().unwrap();
            canales.remove(&session_id);
        }
    }
}

/// Arranca el servidor en el puerto indicado. Se ejecuta en el runtime compartido.
pub async fn iniciar_servidor(puerto: u16) -> Result<(), String> {
    let state = ServerState::nuevo();

    let app = Router::new()
        .route("/ws/{session_id}", get(ws_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{puerto}"))
        .await
        .map_err(|e| format!("No se pudo enlazar el puerto {puerto}: {e}"))?;

    println!("🔌 Servidor de escucha compartida escuchando en el puerto {puerto}");
    axum::serve(listener, app)
        .await
        .map_err(|e| format!("Error en el servidor WebSocket: {e}"))?;
    Ok(())
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Path(session_id): Path<Uuid>,
    State(state): State<ServerState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, session_id, state))
}

async fn handle_socket(socket: WebSocket, session_id: Uuid, state: ServerState) {
    let (mut sender, mut receiver) = socket.split();
    let canal = state.obtener_o_crear_canal(session_id);
    let mut rx = canal.subscribe();

    println!("🔗 Cliente conectado a la sesión {session_id}");

    // Tarea 1: reenviar cada mensaje del canal de broadcast a este cliente.
    let mut send_task = tokio::spawn(async move {
        while let Ok(texto) = rx.recv().await {
            if sender.send(Message::Text(texto)).await.is_err() {
                break;
            }
        }
    });

    // Tarea 2: leer los mensajes de este cliente y publicarlos en el canal.
    let tx = canal.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            match msg {
                Message::Text(texto) => {
                    // Retransmitimos el mensaje tal cual a todos los suscriptores.
                    let _ = tx.send(texto);
                }
                Message::Close(_) => break,
                _ => {} // Ignoramos binario, ping y pong.
            }
        }
    });

    // Cuando una de las dos tareas termine, abortamos la otra.
    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    state.limpiar_si_vacio(session_id, &canal);
    println!("🔌 Cliente desconectado de la sesión {session_id}");
}