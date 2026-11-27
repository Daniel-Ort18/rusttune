use mongodb::bson::oid::ObjectId;
use serde::{Deserialize, Serialize};

/// Documento para un elemento multimedia (canción o video).
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MediaItem {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<ObjectId>,
    pub titulo: String,
    pub url_original: String,
    pub duracion_segundos: Option<u64>,
    pub fuente: String, // "youtube", "soundcloud", etc.
}

/// Documento para una lista de reproducción.
/// Guarda los IDs de los MediaItem que la componen.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Playlist {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<ObjectId>,
    pub nombre: String,
    pub descripcion: String,
    pub media_ids: Vec<ObjectId>, // Referencias a documentos de `media_items`
    pub creada_en: mongodb::bson::DateTime,
}