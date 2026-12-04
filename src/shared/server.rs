use axum::{
    Router,
    extract::{
        Path, State,
        ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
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
    http: Client,
    supabase_url: String,
    supabase_anon_key: String,
}

impl ServerState {
    fn nuevo(supabase_url: String, supabase_anon_key: String) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|error| format!("No se pudo crear el cliente HTTP del servidor: {error}"))?;
        Ok(Self {
            canales: Arc::new(Mutex::new(HashMap::new())),
            cache: Arc::new(Mutex::new(HashMap::new())),
            http,
            supabase_url: supabase_url.trim_end_matches('/').to_string(),
            supabase_anon_key,
        })
    }

    fn obtener_o_crear_canal(&self, session_id: Uuid) -> broadcast::Sender<Utf8Bytes> {
        let mut canales = self.canales.lock().unwrap();
        canales
            .entry(session_id)
            .or_insert_with(|| broadcast::channel(100).0)
            .clone()
    }

    fn limpiar_si_vacio(&self, session_id: Uuid, canal: &broadcast::Sender<Utf8Bytes>) {
        if canal.receiver_count() == 0 {
            self.canales.lock().unwrap().remove(&session_id);
        }
    }

    async fn autorizar(
        &self,
        session_id: Uuid,
        access_token: &str,
    ) -> Result<(Uuid, bool), String> {
        let auth_response = self
            .http
            .get(format!("{}/auth/v1/user", self.supabase_url))
            .header("apikey", &self.supabase_anon_key)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|error| format!("No se pudo validar el token: {error}"))?;
        if !auth_response.status().is_success() {
            return Err("Token de Supabase inválido o expirado.".into());
        }
        let auth_user: UsuarioAuth = auth_response
            .json()
            .await
            .map_err(|error| format!("Respuesta inválida de Supabase Auth: {error}"))?;

        let session_url = format!(
            "{}/rest/v1/shared_sessions?id=eq.{}&select=host_id,guest_id,status",
            self.supabase_url, session_id
        );
        let session_response = self
            .http
            .get(session_url)
            .header("apikey", &self.supabase_anon_key)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|error| format!("No se pudo verificar la sesión: {error}"))?;
        if !session_response.status().is_success() {
            return Err("Supabase rechazó la consulta de sesión.".into());
        }
        let sessions: Vec<AutorizacionSesion> = session_response
            .json()
            .await
            .map_err(|error| format!("Respuesta inválida de sesión: {error}"))?;
        let session = sessions
            .first()
            .ok_or_else(|| "La sesión no existe o no tienes acceso.".to_string())?;
        if session.status != "active" {
            return Err("La sesión aún no está activa.".into());
        }
        let is_host = session.host_id == auth_user.id;
        if !is_host && session.guest_id != Some(auth_user.id) {
            return Err("El usuario no pertenece a esta sesión.".into());
        }
        Ok((auth_user.id, is_host))
    }
}

#[derive(serde::Deserialize)]
struct UsuarioAuth {
    id: Uuid,
}

#[derive(serde::Deserialize)]
struct AutorizacionSesion {
    host_id: Uuid,
    guest_id: Option<Uuid>,
    status: String,
}

pub async fn iniciar_servidor(puerto: u16) -> Result<(), String> {
    let supabase_url = std::env::var("SUPABASE_URL")
        .map_err(|_| "SUPABASE_URL es necesario para proteger WebSocket.".to_string())?;
    let parsed_url = reqwest::Url::parse(&supabase_url)
        .map_err(|error| format!("SUPABASE_URL inválida: {error}"))?;
    let local_host = matches!(
        parsed_url.host_str(),
        Some("localhost" | "127.0.0.1" | "::1")
    );
    if parsed_url.scheme() != "https" && !(parsed_url.scheme() == "http" && local_host) {
        return Err("SUPABASE_URL debe usar HTTPS (HTTP solo se permite en localhost).".into());
    }
    let supabase_anon_key = std::env::var("SUPABASE_ANON_KEY")
        .map_err(|_| "SUPABASE_ANON_KEY es necesario para proteger WebSocket.".to_string())?;
    let state = ServerState::nuevo(supabase_url, supabase_anon_key)?;
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/ws/{session_id}", get(ws_handler))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{puerto}"))
        .await
        .map_err(|error| format!("No se pudo enlazar el puerto {puerto}: {error}"))?;

    println!("Servidor WebSocket escuchando en el puerto {puerto}");
    axum::serve(listener, app)
        .await
        .map_err(|error| format!("Error en el servidor WebSocket: {error}"))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Path(session_id): Path<Uuid>,
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> Response {
    let Some(token) = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    else {
        return (
            StatusCode::UNAUTHORIZED,
            "Se requiere un token de Supabase.",
        )
            .into_response();
    };

    match state.autorizar(session_id, token).await {
        Ok((user_id, is_host)) => {
            ws.on_upgrade(move |socket| handle_socket(socket, session_id, state, user_id, is_host))
        }
        Err(error) => {
            eprintln!("Conexión WebSocket rechazada para {session_id}: {error}");
            (
                StatusCode::FORBIDDEN,
                "No tienes permiso para unirte a esta sesión.",
            )
                .into_response()
        }
    }
}

async fn handle_socket(
    socket: WebSocket,
    session_id: Uuid,
    state: ServerState,
    user_id: Uuid,
    is_host: bool,
) {
    let (mut sender, mut receiver) = socket.split();
    let canal = state.obtener_o_crear_canal(session_id);
    let mut rx = canal.subscribe();
    let estado = state
        .cache
        .lock()
        .unwrap()
        .get(&session_id)
        .cloned()
        .unwrap_or_default();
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
        while let Ok(text) = rx.recv().await {
            if sender.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
    });

    let cache = state.cache.clone();
    let tx = canal.clone();
    let mut receive_task = tokio::spawn(async move {
        while let Some(Ok(incoming)) = receiver.next().await {
            let text = match incoming {
                Message::Text(text) => text,
                Message::Close(_) => break,
                _ => continue,
            };
            let Ok(mut message) = serde_json::from_str::<MensajeWs>(text.as_ref()) else {
                eprintln!("Mensaje WebSocket inválido de {user_id} en {session_id}");
                continue;
            };
            if !evento_permitido(is_host, &message.evento) {
                eprintln!("Evento WebSocket no permitido de {user_id} en {session_id}");
                continue;
            }
            message.sender_id = user_id;
            actualizar_cache(&cache, session_id, &message.evento);
            if let Ok(json) = serde_json::to_string(&message) {
                let _ = tx.send(Utf8Bytes::from(json));
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => receive_task.abort(),
        _ = &mut receive_task => send_task.abort(),
    }
    state.limpiar_si_vacio(session_id, &canal);
}

fn evento_permitido(is_host: bool, evento: &EventoControl) -> bool {
    match evento {
        EventoControl::Play { posicion_segundos }
        | EventoControl::Pause { posicion_segundos }
        | EventoControl::Seek { posicion_segundos } => {
            posicion_segundos.is_finite() && *posicion_segundos >= 0.0
        }
        EventoControl::TrackChange { url } => is_host && url_http_valida(url),
        EventoControl::SyncState {
            url,
            position_seconds,
            ..
        } => {
            is_host
                && position_seconds.is_finite()
                && *position_seconds >= 0.0
                && url.as_deref().is_none_or(url_http_valida)
        }
    }
}

fn url_http_valida(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https"))
}

fn actualizar_cache(
    cache: &Arc<Mutex<HashMap<Uuid, EstadoSesionCache>>>,
    session_id: Uuid,
    evento: &EventoControl,
) {
    let mut cache = cache.lock().unwrap();
    let estado = cache.entry(session_id).or_default();
    match evento {
        EventoControl::Play { posicion_segundos } => {
            estado.is_playing = true;
            estado.position_seconds = *posicion_segundos;
        }
        EventoControl::Pause { posicion_segundos } => {
            estado.is_playing = false;
            estado.position_seconds = *posicion_segundos;
        }
        EventoControl::Seek { posicion_segundos } => estado.position_seconds = *posicion_segundos,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hosts_can_change_tracks_or_broadcast_state() {
        let url = "https://example.com/song";
        assert!(evento_permitido(
            true,
            &EventoControl::TrackChange {
                url: url.to_string()
            }
        ));
        assert!(!evento_permitido(
            false,
            &EventoControl::TrackChange {
                url: url.to_string()
            }
        ));
        assert!(evento_permitido(
            false,
            &EventoControl::Pause {
                posicion_segundos: 10.0
            }
        ));
        assert!(!evento_permitido(
            false,
            &EventoControl::SyncState {
                url: Some(url.to_string()),
                position_seconds: 10.0,
                is_playing: true,
            }
        ));
    }

    #[test]
    fn playback_positions_must_be_finite_and_non_negative() {
        assert!(!evento_permitido(
            true,
            &EventoControl::Seek {
                posicion_segundos: f64::NAN
            }
        ));
        assert!(!evento_permitido(
            true,
            &EventoControl::Pause {
                posicion_segundos: -1.0
            }
        ));
        assert!(!evento_permitido(
            true,
            &EventoControl::TrackChange {
                url: "file:///etc/passwd".into()
            }
        ));
    }
}
