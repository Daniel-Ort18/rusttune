// src/shared/client.rs
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

/// Eventos de control que se sincronizan entre los participantes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "tipo")]
pub enum EventoControl {
    Play { posicion_segundos: f64 },
    Pause { posicion_segundos: f64 },
    Seek { posicion_segundos: f64 },
    TrackChange { url: String },
}

/// Envoltorio con el emisor del evento, para que el receptor pueda
/// filtrar sus propios mensajes y evitar bucles de eco.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MensajeWs {
    pub sender_id: Uuid,
    pub evento: EventoControl,
}

/// Handle que la UI usa para enviar eventos al servidor.
pub struct ClienteWs {
    tx_envio: tokio::sync::mpsc::UnboundedSender<MensajeWs>,
}

impl ClienteWs {
    pub fn enviar(&self, sender_id: Uuid, evento: EventoControl) {
        let _ = self.tx_envio.send(MensajeWs { sender_id, evento });
    }
}

pub async fn conectar(
    session_id: Uuid,
    puerto: u16,
) -> Result<(ClienteWs, std::sync::mpsc::Receiver<MensajeWs>), String> {
    let url = format!("ws://127.0.0.1:{puerto}/ws/{session_id}");
    let (ws_stream, _) = connect_async(&url)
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