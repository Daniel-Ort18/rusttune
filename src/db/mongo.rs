// src/db/mongo.rs
use crate::db::models::{MediaItem, Playlist};
use futures::stream::TryStreamExt;
use std::time::Duration;
use mongodb::{
    bson::{doc, oid::ObjectId},
    options::ClientOptions,
    Client, Collection,
};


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
        // Tiempo máximo para establecer una conexión TCP con un servidor.
        opts.connect_timeout = Some(Duration::from_secs(240));
        // Tiempo máximo para seleccionar un servidor (primario) para una operación.
        opts.server_selection_timeout = Some(Duration::from_secs(240));

        let client = Client::with_options(opts)
            .map_err(|e| format!("No se pudo crear el cliente de MongoDB: {e}"))?;

        // Ping de verificación (opcional pero útil)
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

    /// Inserta un nuevo media item y devuelve el ID generado.
    pub async fn insertar_media(&self, item: MediaItem) -> Result<ObjectId, String> {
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

    /// Obtiene todos los media items (filtro vacío).
    pub async fn listar_media(&self) -> Result<Vec<MediaItem>, String> {
        let mut cursor = self
            .media_collection()
            .find(doc! {}) // en driver 3.x: Document, no Option<Document>
            .await
            .map_err(|e| format!("Error al consultar media: {e}"))?;

        cursor
            .try_collect()
            .await
            .map_err(|e| format!("Error al recolectar media: {e}"))
    }

    /// Actualiza el título de un media item por su ID.
    pub async fn actualizar_titulo_media(
        &self,
        id: &ObjectId,
        nuevo_titulo: &str,
    ) -> Result<(), String> {
        self.media_collection()
            .update_one(
                doc! { "_id": id },
                doc! { "$set": { "titulo": nuevo_titulo } },
            )
            .await
            .map_err(|e| format!("Error al actualizar media: {e}"))?;
        Ok(())
    }

    /// Elimina un media item por su ID.
    pub async fn eliminar_media(&self, id: &ObjectId) -> Result<(), String> {
        self.media_collection()
            .delete_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al eliminar media: {e}"))?;
        Ok(())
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
        let mut cursor = self
            .playlist_collection()
            .find(doc! {})
            .await
            .map_err(|e| format!("Error al consultar playlists: {e}"))?;
        cursor
            .try_collect()
            .await
            .map_err(|e| format!("Error al recolectar playlists: {e}"))
    }
}