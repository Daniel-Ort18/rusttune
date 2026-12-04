// ===== Cliente y operaciones de MongoDB =====
use crate::db::models::{MediaItem, Playlist};
use futures::stream::TryStreamExt;
use mongodb::{
    Client, Collection,
    bson::{doc, oid::ObjectId},
    options::ClientOptions,
};
use std::time::Duration;

/// Comparte la conexión MongoDB entre las operaciones de la aplicación.
#[derive(Clone)]
pub struct MongoClient {
    client: Client,
}

impl MongoClient {
    /// Conecta con MongoDB y verifica la disponibilidad del servidor.
    pub async fn conectar(uri: &str) -> Result<Self, String> {
        let mut opts = ClientOptions::parse(uri)
            .await
            .map_err(|e| format!("URI de MongoDB inválida: {e}"))?;

        opts.app_name = Some("RustTune".to_string());

        // ===== Configuración de tiempos límite =====
        opts.connect_timeout = Some(Duration::from_secs(15));
        opts.server_selection_timeout = Some(Duration::from_secs(15));

        let client = Client::with_options(opts)
            .map_err(|e| format!("No se pudo crear el cliente de MongoDB: {e}"))?;

        // ===== Verificación de conectividad =====
        client
            .database("admin")
            .run_command(doc! { "ping": 1 })
            .await
            .map_err(|e| format!("No se pudo conectar a MongoDB Atlas: {e}"))?;

        Ok(Self { client })
    }

    /// Devuelve la base de datos usada por RustTune.
    fn db(&self) -> mongodb::Database {
        self.client.database("rusttune")
    }

    /// Selecciona la colección de elementos multimedia.
    fn media_collection(&self) -> Collection<MediaItem> {
        self.db().collection("media_items")
    }

    /// Selecciona la colección de listas de reproducción.
    fn playlist_collection(&self) -> Collection<Playlist> {
        self.db().collection("playlists")
    }

    // ===== Operaciones de elementos multimedia =====

    /// Inserta un elemento multimedia o devuelve su identificador existente.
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

    /// Busca un elemento multimedia mediante su identificador.
    pub async fn obtener_media_por_id(&self, id: &ObjectId) -> Result<Option<MediaItem>, String> {
        self.media_collection()
            .find_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al obtener media: {e}"))
    }

    /// Devuelve el catálogo multimedia completo, ordenado por título.
    pub async fn listar_medias(&self) -> Result<Vec<MediaItem>, String> {
        let cursor = self
            .media_collection()
            .find(doc! {})
            .await
            .map_err(|e| format!("Error al consultar el catálogo multimedia: {e}"))?;
        let mut medias: Vec<MediaItem> = cursor
            .try_collect()
            .await
            .map_err(|e| format!("Error al recolectar el catálogo multimedia: {e}"))?;
        medias.sort_by(|a, b| a.titulo.to_lowercase().cmp(&b.titulo.to_lowercase()));
        Ok(medias)
    }

    /// Actualiza los campos editables de un medio.
    pub async fn actualizar_media(
        &self,
        id: &ObjectId,
        titulo: &str,
        url_original: &str,
    ) -> Result<(), String> {
        let resultado = self
            .media_collection()
            .update_one(
                doc! { "_id": id },
                doc! { "$set": { "titulo": titulo, "url_original": url_original } },
            )
            .await
            .map_err(|e| format!("Error al actualizar media: {e}"))?;
        if resultado.matched_count == 0 {
            return Err("Elemento multimedia no encontrado".to_string());
        }
        Ok(())
    }

    /// Elimina un medio y todas las referencias a este en listas.
    pub async fn eliminar_media(&self, id: &ObjectId) -> Result<(), String> {
        self.playlist_collection()
            .update_many(
                doc! { "media_ids": id },
                doc! { "$pull": { "media_ids": id } },
            )
            .await
            .map_err(|e| format!("Error al quitar referencias de listas: {e}"))?;
        let resultado = self
            .media_collection()
            .delete_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al eliminar media: {e}"))?;
        if resultado.deleted_count == 0 {
            return Err("Elemento multimedia no encontrado".to_string());
        }
        Ok(())
    }

    // ===== Operaciones de listas de reproducción =====

    /// Inserta una lista y devuelve el identificador generado.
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

    /// Devuelve todas las listas almacenadas.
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

    /// Busca una lista por identificador y devuelve `None` si falta.
    pub async fn obtener_playlist(&self, id: &ObjectId) -> Result<Option<Playlist>, String> {
        self.playlist_collection()
            .find_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al obtener playlist: {e}"))
    }

    /// Añade un elemento a la lista sin duplicar referencias.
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

    /// Elimina una referencia multimedia de la lista indicada.
    pub async fn quitar_media_de_playlist(
        &self,
        playlist_id: &ObjectId,
        media_id: &ObjectId,
        eliminar_si_huerfana: bool,
    ) -> Result<bool, String> {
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
        if resultado.modified_count == 0 {
            return Ok(false);
        }
        if !eliminar_si_huerfana {
            return Ok(false);
        }
        self.eliminar_media_si_huerfana(media_id).await
    }

    /// Elimina una lista y opcionalmente los medios que queden sin referencias.
    pub async fn eliminar_playlist(
        &self,
        id: &ObjectId,
        eliminar_huerfanos: bool,
    ) -> Result<usize, String> {
        let playlist = self
            .playlist_collection()
            .find_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al buscar playlist: {e}"))?
            .ok_or_else(|| "Playlist no encontrada".to_string())?;
        let resultado = self
            .playlist_collection()
            .delete_one(doc! { "_id": id })
            .await
            .map_err(|e| format!("Error al eliminar playlist: {e}"))?;
        if resultado.deleted_count == 0 {
            return Err("Playlist no encontrada".to_string());
        }
        if !eliminar_huerfanos {
            return Ok(0);
        }
        let mut eliminados = 0;
        for media_id in playlist.media_ids {
            if self.eliminar_media_si_huerfana(&media_id).await? {
                eliminados += 1;
            }
        }
        Ok(eliminados)
    }

    async fn eliminar_media_si_huerfana(&self, media_id: &ObjectId) -> Result<bool, String> {
        let referencias = self
            .playlist_collection()
            .count_documents(doc! { "media_ids": media_id })
            .await
            .map_err(|e| format!("Error al comprobar referencias de media: {e}"))?;
        if referencias > 0 {
            return Ok(false);
        }
        let resultado = self
            .media_collection()
            .delete_one(doc! { "_id": media_id })
            .await
            .map_err(|e| format!("Error al eliminar media huérfana: {e}"))?;
        Ok(resultado.deleted_count > 0)
    }
}
