// ===== Operaciones y consultas de listas de reproducción =====
use super::*;

impl RustTuneApp {
    pub(super) fn cargar_medias_catalogo(&mut self) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.listar_medias().await);
        });
        self.rx_medias_catalogo = Some(rx);
    }

    pub(super) fn poll_medias_catalogo(&mut self) {
        let Some(rx) = &self.rx_medias_catalogo else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(medias)) => {
                if self
                    .media_seleccionada_catalogo
                    .is_some_and(|id| !medias.iter().any(|media| media.id == Some(id)))
                {
                    self.media_seleccionada_catalogo = None;
                    self.media_confirmar_eliminacion = None;
                }
                self.medias_catalogo = medias;
                self.rx_medias_catalogo = None;
            }
            Ok(Err(error)) => {
                self.mensaje_error = Some(format!("Error cargando el catálogo: {error}"));
                self.rx_medias_catalogo = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_medias_catalogo = None;
            }
        }
    }

    pub(super) fn reproducir_media_catalogo(&mut self, media_id: ObjectId) {
        let Some(media) = self
            .medias_catalogo
            .iter()
            .find(|media| media.id == Some(media_id))
            .cloned()
        else {
            self.mensaje_error = Some("El medio ya no está en el catálogo.".into());
            self.cargar_medias_catalogo();
            return;
        };
        self.playlist_reproduciendo = None;
        self.indice_reproduciendo = 0;
        self.ultimo_media_id = Some(media_id);
        self.url_input = media.url_original;
        self.iniciar_descarga(OrigenCarga::Biblioteca);
    }

    pub(super) fn actualizar_media(
        &mut self,
        media_id: ObjectId,
        titulo: String,
        url_original: String,
    ) {
        let Some(mongo) = self.mongo.clone() else {
            self.mensaje_error = Some("MongoDB no está conectado.".into());
            return;
        };
        let titulo = titulo.trim().to_string();
        let url_original = url_original.trim().to_string();
        if titulo.is_empty() || url_original.is_empty() {
            self.mensaje_error = Some("El título y la URL no pueden estar vacíos.".into());
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let result = mongo
                .actualizar_media(&media_id, &titulo, &url_original)
                .await;
            let _ = tx.send((media_id, result));
        });
        self.rx_actualizar_media = Some(rx);
    }

    pub(super) fn poll_actualizar_media(&mut self) {
        let Some(rx) = &self.rx_actualizar_media else {
            return;
        };
        match rx.try_recv() {
            Ok((media_id, Ok(()))) => {
                if self
                    .media_edicion
                    .as_ref()
                    .is_some_and(|(editing_id, _, _)| *editing_id == media_id)
                {
                    self.media_edicion = None;
                }
                self.rx_actualizar_media = None;
                self.mensaje_error = None;
                self.cargar_medias_catalogo();
                if let Some(playlist_id) = self.medias_playlist_id {
                    self.cargar_medias_de_playlist(playlist_id);
                }
            }
            Ok((_, Err(error))) => {
                self.mensaje_error = Some(format!("Error actualizando medio: {error}"));
                self.rx_actualizar_media = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_actualizar_media = None;
            }
        }
    }

    pub(super) fn eliminar_media(&mut self, media_id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else {
            self.mensaje_error = Some("MongoDB no está conectado.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let result = mongo.eliminar_media(&media_id).await;
            let _ = tx.send((media_id, result));
        });
        self.rx_eliminar_media = Some(rx);
    }

    pub(super) fn poll_eliminar_media(&mut self) {
        let Some(rx) = &self.rx_eliminar_media else {
            return;
        };
        match rx.try_recv() {
            Ok((media_id, Ok(()))) => {
                self.media_confirmar_eliminacion = None;
                if self.media_seleccionada_catalogo == Some(media_id) {
                    self.media_seleccionada_catalogo = None;
                }
                self.rx_eliminar_media = None;
                self.mensaje_error = None;
                if let Some(playlist_id) = self.medias_playlist_id {
                    self.ajustar_reproduccion_tras_quitar_media(playlist_id, media_id);
                }
                if self.cancion_actual_id() == Some(media_id) {
                    self.salir_de_playlist();
                    self.ultimo_media_id = None;
                }
                for playlist in &mut self.playlists {
                    playlist.media_ids.retain(|id| *id != media_id);
                }
                self.medias_playlist_actual
                    .retain(|(id, _)| *id != media_id);
                self.cargar_medias_catalogo();
                self.cargar_playlists();
                if let Some(playlist_id) = self.medias_playlist_id {
                    self.cargar_medias_de_playlist(playlist_id);
                }
            }
            Ok((_, Err(error))) => {
                self.mensaje_error = Some(format!("Error eliminando medio: {error}"));
                self.rx_eliminar_media = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_eliminar_media = None;
            }
        }
    }

    fn ajustar_reproduccion_tras_quitar_media(
        &mut self,
        playlist_id: ObjectId,
        media_id: ObjectId,
    ) {
        if self.playlist_reproduciendo != Some(playlist_id) {
            return;
        }
        let Some(indice_eliminado) = self
            .medias_playlist_actual
            .iter()
            .position(|(id, _)| *id == media_id)
        else {
            return;
        };
        if indice_eliminado == self.indice_reproduciendo {
            self.salir_de_playlist();
        } else if indice_eliminado < self.indice_reproduciendo {
            self.indice_reproduciendo -= 1;
        }
    }

    pub(super) fn cancion_actual_id(&self) -> Option<ObjectId> {
        if let Some(playlist_id) = self.playlist_reproduciendo {
            if self.medias_playlist_id == Some(playlist_id) {
                return self
                    .medias_playlist_actual
                    .get(self.indice_reproduciendo)
                    .map(|(media_id, _)| *media_id);
            }
        }

        if self.rx_media_insertado.is_none() {
            self.ultimo_media_id
        } else {
            None
        }
    }

    pub(super) fn agregar_cancion_actual_a_lista(&mut self) {
        let Some(playlist_id) = self.playlist_seleccionada else {
            self.abrir_pestana(PanelTab::Playlists);
            self.mensaje_error = Some("Selecciona una lista de reproducción.".into());
            return;
        };
        let Some(media_id) = self.cancion_actual_id() else {
            self.mensaje_error = Some("No hay una canción actual lista para añadir.".into());
            return;
        };
        if self.rx_agregar_a_playlist.is_some() {
            return;
        }
        if self
            .playlists
            .iter()
            .find(|playlist| playlist.id == Some(playlist_id))
            .is_some_and(|playlist| playlist.media_ids.contains(&media_id))
        {
            self.mensaje_error = Some("La canción ya está en esta lista.".into());
            return;
        }

        self.mensaje_error = None;
        self.agregar_a_playlist(playlist_id, media_id);
    }

    pub(super) fn crear_playlist(&mut self) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let nombre = self.nueva_playlist_nombre.trim().to_string();
        let desc = self.nueva_playlist_desc.trim().to_string();
        if nombre.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let p = Playlist {
                id: None,
                nombre,
                descripcion: desc,
                media_ids: vec![],
                creada_en: mongodb::bson::DateTime::now(),
            };
            let _ = tx.send(mongo.insertar_playlist(p).await);
        });
        self.rx_crear_playlist = Some(rx);
    }

    pub(super) fn poll_crear_playlist(&mut self) {
        let Some(rx) = &self.rx_crear_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(id)) => {
                self.nueva_playlist_nombre.clear();
                self.nueva_playlist_desc.clear();
                self.playlist_seleccionada = Some(id);
                self.rx_crear_playlist = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_crear_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_crear_playlist = None;
            }
        }
    }

    pub(super) fn cargar_playlists(&mut self) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.listar_playlists().await);
        });
        self.rx_playlists = Some(rx);
    }

    pub(super) fn poll_playlists(&mut self) {
        let Some(rx) = &self.rx_playlists else { return };
        match rx.try_recv() {
            Ok(Ok(ps)) => {
                self.playlists = ps;
                self.rx_playlists = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_playlists = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_playlists = None;
            }
        }
    }

    pub(super) fn agregar_a_playlist(&mut self, pid: ObjectId, mid: ObjectId) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.agregar_media_a_playlist(&pid, &mid).await);
        });
        self.rx_agregar_a_playlist = Some(rx);
    }

    pub(super) fn poll_agregar_a_playlist(&mut self) {
        let Some(rx) = &self.rx_agregar_a_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                self.rx_agregar_a_playlist = None;
                self.cargar_playlists();
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_agregar_a_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_agregar_a_playlist = None;
            }
        }
    }

    pub(super) fn confirmar_eliminar_playlist(&mut self, id: ObjectId, limpiar_huerfanos: bool) {
        let Some(mongo) = self.mongo.clone() else {
            self.mensaje_error = Some("MongoDB no está conectado.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let result = mongo.eliminar_playlist(&id, limpiar_huerfanos).await;
            let _ = tx.send((id, result));
        });
        self.rx_eliminar_playlist = Some(rx);
    }

    pub(super) fn poll_eliminar_playlist(&mut self) {
        let Some(rx) = &self.rx_eliminar_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok((playlist_id, Ok(eliminados))) => {
                if self.playlist_reproduciendo == Some(playlist_id) {
                    self.salir_de_playlist();
                }
                if self.playlist_seleccionada == Some(playlist_id) {
                    self.playlist_seleccionada = None;
                    self.medias_playlist_actual.clear();
                    self.medias_playlist_id = None;
                }
                self.playlist_confirmar_eliminacion = None;
                self.rx_eliminar_playlist = None;
                self.cargar_playlists();
                self.cargar_medias_catalogo();
                if eliminados > 0 {
                    self.mensaje_error = Some(format!(
                        "Lista eliminada; se limpiaron {eliminados} medios huérfanos."
                    ));
                }
            }
            Ok((_, Err(e))) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_eliminar_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_eliminar_playlist = None;
            }
        }
    }

    pub(super) fn poll_media_insertado(&mut self) {
        let Some(rx) = &self.rx_media_insertado else {
            return;
        };
        match rx.try_recv() {
            Ok((url, Ok(id))) => {
                if self.url_input == url {
                    self.ultimo_media_id = Some(id);
                }
                self.rx_media_insertado = None;
                self.cargar_medias_catalogo();
            }
            Ok((_, Err(e))) => {
                self.mensaje_error = Some(format!("No se pudo guardar el medio: {e}"));
                self.rx_media_insertado = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_media_insertado = None;
            }
        }
    }

    pub(super) fn agregar_a_playlist_por_url(&mut self, pid: ObjectId, url: String) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let Some(binarios) = self.binarios.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let r = (|| -> Result<ObjectId, String> {
                let (titulo, duracion) = obtener_metadatos(&url, &binarios)?;
                crate::runtime().block_on(async {
                    let item = MediaItem {
                        id: None,
                        titulo,
                        url_original: url,
                        duracion_segundos: duracion,
                        fuente: "youtube".to_string(),
                    };
                    let mid = mongo.insertar_media(item).await?;
                    mongo.agregar_media_a_playlist(&pid, &mid).await?;
                    Ok(mid)
                })
            })();
            let _ = tx.send(r);
        });
        self.rx_agregar_por_url = Some(rx);
    }

    pub(super) fn poll_agregar_por_url(&mut self) {
        let Some(rx) = &self.rx_agregar_por_url else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(_)) => {
                println!("✅ Canción añadida por URL");
                self.nueva_url_playlist.clear();
                self.rx_agregar_por_url = None;
                self.cargar_playlists();
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_agregar_por_url = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_agregar_por_url = None;
            }
        }
    }

    // ===== Consulta y eliminación de canciones de listas =====

    pub(super) fn cargar_medias_de_playlist(&mut self, playlist_id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        self.medias_playlist_id = Some(playlist_id);
        self.medias_playlist_actual.clear();
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let p = mongo
                    .obtener_playlist(&playlist_id)
                    .await?
                    .ok_or_else(|| "La lista de reproducción no existe".to_string())?;
                let mut items: Vec<(ObjectId, String)> = Vec::with_capacity(p.media_ids.len());
                for mid in &p.media_ids {
                    match mongo.obtener_media_por_id(mid).await? {
                        Some(m) => items.push((*mid, m.titulo)),
                        None => items.push((*mid, "(desconocido)".to_string())),
                    }
                }
                Ok::<Vec<(ObjectId, String)>, String>(items)
            }
            .await;
            let _ = tx.send((playlist_id, r));
        });
        self.rx_medias_playlist = Some(rx);
    }

    pub(super) fn poll_medias_playlist(&mut self) {
        let Some(rx) = &self.rx_medias_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok((playlist_id, Ok(items))) => {
                if self.medias_playlist_id == Some(playlist_id) {
                    self.medias_playlist_actual = items;
                }
                self.rx_medias_playlist = None;
            }
            Ok((playlist_id, Err(e))) => {
                if self.medias_playlist_id == Some(playlist_id) {
                    self.mensaje_error = Some(format!("Error cargando canciones: {e}"));
                }
                self.rx_medias_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_medias_playlist = None;
            }
        }
    }

    pub(super) fn confirmar_quitar_de_playlist(
        &mut self,
        playlist_id: ObjectId,
        media_id: ObjectId,
        eliminar_si_huerfana: bool,
    ) {
        let Some(mongo) = self.mongo.clone() else {
            self.mensaje_error = Some("MongoDB no está conectado.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let result = mongo
                .quitar_media_de_playlist(&playlist_id, &media_id, eliminar_si_huerfana)
                .await;
            let _ = tx.send(((playlist_id, media_id), result));
        });
        self.rx_quitar_de_playlist = Some(rx);
    }

    pub(super) fn poll_quitar_de_playlist(&mut self) {
        let Some(rx) = &self.rx_quitar_de_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(((playlist_id, media_id), Ok(eliminada))) => {
                if self.quitar_media_confirmacion == Some((playlist_id, media_id)) {
                    self.quitar_media_confirmacion = None;
                }
                self.ajustar_reproduccion_tras_quitar_media(playlist_id, media_id);
                if let Some(playlist) = self
                    .playlists
                    .iter_mut()
                    .find(|playlist| playlist.id == Some(playlist_id))
                {
                    playlist.media_ids.retain(|id| *id != media_id);
                }
                if self.medias_playlist_id == Some(playlist_id) {
                    self.medias_playlist_actual
                        .retain(|(id, _)| *id != media_id);
                }
                self.rx_quitar_de_playlist = None;
                self.cargar_playlists();
                if eliminada {
                    self.cargar_medias_catalogo();
                    self.mensaje_error = Some("Medio huérfano eliminado del catálogo.".into());
                }
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok((_, Err(e))) => {
                self.mensaje_error = Some(format!("Error eliminando canción: {e}"));
                self.rx_quitar_de_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_quitar_de_playlist = None;
            }
        }
    }
}
