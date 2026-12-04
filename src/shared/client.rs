// ===== Cliente WebSocket y eventos de control =====
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest, http::header::AUTHORIZATION},
};
use uuid::Uuid;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "tipo")]
pub enum EventoControl {
    Play {
        posicion_segundos: f64,
    },
    Pause {
        posicion_segundos: f64,
    },
    Seek {
        posicion_segundos: f64,
    },
    TrackChange {
        url: String,
    },
    /// Sincroniza pista, posición y reproducción entre participantes.
    SyncState {
        url: Option<String>,
        position_seconds: f64,
        is_playing: bool,
    },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MensajeWs {
    pub sender_id: Uuid,
    pub evento: EventoControl,
}

pub struct ClienteWs {
    tx_envio: tokio::sync::mpsc::UnboundedSender<MensajeWs>,
}

impl ClienteWs {
    /// Envía un evento de control asociado al usuario indicado.
    pub fn enviar(&self, sender_id: Uuid, evento: EventoControl) {
        let _ = self.tx_envio.send(MensajeWs { sender_id, evento });
    }
}

/// Abre una conexión WebSocket y crea canales de envío y recepción.
pub async fn conectar(
    session_id: Uuid,
    server_url: &str,
    access_token: &str,
) -> Result<(ClienteWs, std::sync::mpsc::Receiver<MensajeWs>), String> {
    let mut request = crear_request(session_id, server_url)?;
    let authorization = format!("Bearer {access_token}")
        .parse()
        .map_err(|error| format!("No se pudo construir la autorización WebSocket: {error}"))?;
    request.headers_mut().insert(AUTHORIZATION, authorization);

    let (ws_stream, _) = connect_async(request)
        .await
        .map_err(|e| format!("No se pudo conectar al servidor WebSocket: {e}"))?;

    let (mut write, mut read) = ws_stream.split();
    let (tx_envio, mut rx_envio) = tokio::sync::mpsc::unbounded_channel::<MensajeWs>();
    let (tx_recv, rx_recv) = std::sync::mpsc::channel::<MensajeWs>();

    tokio::spawn(async move {
        while let Some(msg) = rx_envio.recv().await {
            let json = match serde_json::to_string(&msg) {
                Ok(s) => s,
                Err(_) => continue,
            };
            if write.send(Message::Text(json.into())).await.is_err() {
                break;
            }
        }
    });

    tokio::spawn(async move {
        while let Some(Ok(msg)) = read.next().await {
            if let Message::Text(texto) = msg {
                if let Ok(mensaje) = serde_json::from_str::<MensajeWs>(texto.as_ref()) {
                    if tx_recv.send(mensaje).is_err() {
                        break;
                    }
                }
            }
        }
    });

    Ok((ClienteWs { tx_envio }, rx_recv))
}

fn crear_request(
    session_id: Uuid,
    server_url: &str,
) -> Result<tokio_tungstenite::tungstenite::http::Request<()>, String> {
    let url = format!("{}/ws/{session_id}", server_url.trim_end_matches('/'));
    let request = url
        .into_client_request()
        .map_err(|error| format!("URL WebSocket inválida: {error}"))?;
    let host = request.uri().host().unwrap_or_default();
    if request.uri().scheme_str() == Some("ws")
        && !matches!(host, "127.0.0.1" | "localhost" | "::1")
    {
        return Err("Las conexiones WebSocket públicas deben usar wss://.".into());
    }
    if !matches!(request.uri().scheme_str(), Some("ws" | "wss")) {
        return Err("La URL del servidor debe usar ws:// o wss://.".into());
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_websocket_requires_tls_but_local_development_is_allowed() {
        let session_id = Uuid::nil();
        assert!(crear_request(session_id, "ws://example.com").is_err());
        assert!(crear_request(session_id, "wss://example.com").is_ok());
        assert!(crear_request(session_id, "ws://127.0.0.1:3000").is_ok());
    }
}
