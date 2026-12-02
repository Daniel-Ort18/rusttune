// ===== Modelos persistidos en MongoDB =====
use mongodb::bson::oid::ObjectId;
use serde::{Deserialize, Serialize};

/// Representa una canción o video almacenado.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MediaItem {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<ObjectId>,
    pub titulo: String,
    pub url_original: String,
    pub duracion_segundos: Option<u64>,
    pub fuente: String, // Identifica el servicio de origen del contenido.
}

/// Representa una lista y sus referencias a contenido multimedia.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Playlist {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<ObjectId>,
    pub nombre: String,
    pub descripcion: String,
    pub media_ids: Vec<ObjectId>, // Identificadores de elementos multimedia asociados.
    pub creada_en: mongodb::bson::DateTime,
}