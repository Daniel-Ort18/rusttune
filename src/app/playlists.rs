// ===== Operaciones y consultas de listas de reproducción =====
use super::*;

impl RustTuneApp {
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

    pub(super) fn eliminar_playlist(&mut self, id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(mongo.eliminar_playlist(&id).await);
        });
        self.rx_eliminar_playlist = Some(rx);
    }

    pub(super) fn poll_eliminar_playlist(&mut self) {
        let Some(rx) = &self.rx_eliminar_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                if self.playlist_reproduciendo == self.playlist_seleccionada {
                    self.salir_de_playlist();
                }
                self.playlist_seleccionada = None;
                self.medias_playlist_actual.clear();
                self.medias_playlist_id = None;
                self.rx_eliminar_playlist = None;
                self.cargar_playlists();
            }
            Ok(Err(e)) => {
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
            Ok(Ok(id)) => {
                self.ultimo_media_id = Some(id);
                self.rx_media_insertado = None;
            }
            Ok(Err(e)) => {
                eprintln!("Error guardando media: {e}");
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

    pub(super) fn quitar_de_playlist(&mut self, playlist_id: ObjectId, media_id: ObjectId) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let _ = tx.send(
                mongo
                    .quitar_media_de_playlist(&playlist_id, &media_id)
                    .await,
            );
        });
        self.rx_quitar_de_playlist = Some(rx);
    }

    pub(super) fn poll_quitar_de_playlist(&mut self) {
        let Some(rx) = &self.rx_quitar_de_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                self.rx_quitar_de_playlist = None;
                self.cargar_playlists();
                if let Some(pid) = self.playlist_seleccionada {
                    self.cargar_medias_de_playlist(pid);
                }
            }
            Ok(Err(e)) => {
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
