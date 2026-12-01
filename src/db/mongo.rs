// src/db/mongo.rs
use crate::db::models::{MediaItem, Playlist};
use futures::stream::TryStreamExt;
use mongodb::{
    bson::{doc, oid::ObjectId},
    options::ClientOptions,
    Client, Collection,
};
use std::time::Duration;

/// Cliente de MongoDB que se reutiliza en toda la aplicación.
#[derive(Clone)]
pub struct MongoClient {
    client: Client,
}

impl MongoClient {
    /// Crea un cliente a partir de la URI de conexión.
    pub async fn conectar(uri: &str) -> Result<Self, String> {
        let mut opts = ClientOptions::parse(uri)
            .await
            .map_err(|e| format!("URI de MongoDB inválida: {e}"))?;

        opts.app_name = Some("RustTune".to_string());

        // --- Timeouts ampliados para redes con latencia alta ---
        opts.connect_timeout = Some(Duration::from_secs(15));
        opts.server_selection_timeout = Some(Duration::from_secs(15));

        let client = Client::with_options(opts)
            .map_err(|e| format!("No se pudo crear el cliente de MongoDB: {e}"))?;

        // Ping de verificación
        client
            .database("admin")
            .run_command(doc! { "ping": 1 })
            .await
            .map_err(|e| format!("No se pudo conectar a MongoDB Atlas: {e}"))?;

        Ok(Self { client })
    }

    fn db(&self) -> mongodb::Database {
        self.client.database("rusttune")
    }

    fn media_collection(&self) -> Collection<MediaItem> {
        self.db().collection("media_items")
    }

    fn playlist_collection(&self) -> Collection<Playlist> {
        self.db().collection("playlists")
    }

    // ---------- CRUD para MediaItem ----------

    /// Inserta un media item deduplicando por `url_original`.
    /// Si ya existe una canción con la misma URL, devuelve su ObjectId existente.
    pub async fn insertar_media(&self, item: MediaItem) -> Result<ObjectId, String> {
        if let Some(existing) = self
            .media_collection()
            .find_one(doc! { "url_original": &item.url_original })
            .await
            .map_err(|e| format!("Error al buscar media existente: {e}"))?
        {
            if let Some(id) = existing.id {
                return Ok(id);
            }
        }
        let result = self
            .media_collection()
            .insert_one(item)
            .await
            .map_err(|e| format!("Error al insertar media: {e}"))?;
        result
            .inserted_id
            .as_object_id()
            .ok_or_else(|| "MongoDB no devolvió un ObjectId válido".to_string())
    }

    /// Obtiene un MediaItem por su ObjectId.
    pub async fn obtener_media_por_id(&self, id: &ObjectId) -> Result<Option<MediaItem>, String> {
        self.media_collection()
            .find_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al obtener media: {e}"))
    }

    // ---------- CRUD para Playlist ----------

    pub async fn insertar_playlist(&self, playlist: Playlist) -> Result<ObjectId, String> {
        let result = self
            .playlist_collection()
            .insert_one(playlist)
            .await
            .map_err(|e| format!("Error al insertar playlist: {e}"))?;
        result
            .inserted_id
            .as_object_id()
            .ok_or_else(|| "MongoDB no devolvió un ObjectId válido".to_string())
    }

    pub async fn listar_playlists(&self) -> Result<Vec<Playlist>, String> {
        let cursor = self
            .playlist_collection()
            .find(doc! {})
            .await
            .map_err(|e| format!("Error al consultar playlists: {e}"))?;
        cursor
            .try_collect()
            .await
            .map_err(|e| format!("Error al recolectar playlists: {e}"))
    }

    /// Obtiene una playlist por su ObjectId. Devuelve `None` si no existe.
    pub async fn obtener_playlist(&self, id: &ObjectId) -> Result<Option<Playlist>, String> {
        self.playlist_collection()
            .find_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al obtener playlist: {e}"))
    }

    /// Añade un media_id a la lista `media_ids` de una playlist.
    /// Usa `$addToSet` para evitar duplicados.
    pub async fn agregar_media_a_playlist(
        &self,
        playlist_id: &ObjectId,
        media_id: &ObjectId,
    ) -> Result<(), String> {
        self.playlist_collection()
            .update_one(
                doc! { "_id": playlist_id },
                doc! { "$addToSet": { "media_ids": media_id } },
            )
            .await
            .map_err(|e| format!("Error al agregar media a playlist: {e}"))?;
        Ok(())
    }

    /// Quita una referencia `media_id` del arreglo `media_ids` de una playlist.
    /// Usa `$pull` para eliminar la referencia sin tocar el resto.
    pub async fn quitar_media_de_playlist(
        &self,
        playlist_id: &ObjectId,
        media_id: &ObjectId,
    ) -> Result<(), String> {
        let resultado = self
            .playlist_collection()
            .update_one(
                doc! { "_id": playlist_id },
                doc! { "$pull": { "media_ids": media_id } },
            )
            .await
            .map_err(|e| format!("Error al quitar media de playlist: {e}"))?;
        if resultado.matched_count == 0 {
            return Err("Playlist no encontrada".to_string());
        }
        Ok(())
    }

    /// Elimina una playlist por su ObjectId.
    pub async fn eliminar_playlist(&self, id: &ObjectId) -> Result<(), String> {
        self.playlist_collection()
            .delete_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al eliminar playlist: {e}"))?;
        Ok(())
    }
}