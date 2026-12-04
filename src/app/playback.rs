// ===== Reproducción, descargas y navegación de canciones =====
use super::*;

impl RustTuneApp {
    pub(super) fn posicion_actual(&self) -> f64 {
        self.posicion_base
            + self
                .tiempo_inicio_play
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
    }

    pub(super) fn buscar_posicion(&mut self, posicion: f64) {
        let Some(reproductor) = &self.reproductor else {
            return;
        };
        match reproductor.buscar(posicion) {
            Ok(()) => {
                self.posicion_base = posicion;
                self.seek_pos = posicion;
                if self.tiempo_inicio_play.is_some() {
                    self.tiempo_inicio_play = Some(Instant::now());
                }
            }
            Err(error) => {
                self.mensaje_error = Some(format!("No se pudo cambiar la posición: {error}"));
            }
        }
    }

    pub(super) fn sync_periodico_host(&mut self) {
        if !self.es_host || self.estado_ws != EstadoWs::Conectado {
            return;
        }
        if self.estado != EstadoReproduccion::Reproduciendo {
            return;
        }
        let ahora = Instant::now();
        let debe = self
            .last_sync
            .map_or(true, |t| ahora.duration_since(t) >= Duration::from_secs(2));
        if debe {
            let url = if self.url_input.trim().is_empty() {
                None
            } else {
                Some(self.url_input.clone())
            };
            self.enviar_evento_ws(EventoControl::SyncState {
                url,
                position_seconds: self.posicion_actual(),
                is_playing: true,
            });
            self.last_sync = Some(ahora);
        }
    }

    // ===== Reproducción y navegación de listas =====

    pub(super) fn cargar_cancion_de_playlist(&mut self, playlist_id: ObjectId, indice: usize) {
        let Some(mongo) = self.mongo.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let p = mongo
                    .obtener_playlist(&playlist_id)
                    .await?
                    .ok_or_else(|| "La lista de reproducción no existe".to_string())?;
                let mid = p.media_ids.get(indice).ok_or_else(|| {
                    format!(
                        "Índice {} fuera de rango (tamaño: {})",
                        indice,
                        p.media_ids.len()
                    )
                })?;
                mongo
                    .obtener_media_por_id(mid)
                    .await?
                    .ok_or_else(|| "Media no existe".to_string())
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_cargar_media_playlist = Some(rx);
    }

    pub(super) fn poll_cargar_media_playlist(&mut self) {
        let Some(rx) = &self.rx_cargar_media_playlist else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(media)) => {
                self.url_input = media.url_original.clone();
                self.iniciar_descarga(OrigenCarga::Local);
                self.rx_cargar_media_playlist = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error al cargar desde la lista: {e}"));
                self.rx_cargar_media_playlist = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_cargar_media_playlist = None;
            }
        }
    }

    pub(super) fn reproducir_playlist(&mut self, playlist_id: ObjectId) {
        self.playlist_reproduciendo = Some(playlist_id);
        self.playlist_seleccionada = Some(playlist_id);
        self.indice_reproduciendo = 0;
        self.cargar_medias_de_playlist(playlist_id);
        self.cargar_cancion_de_playlist(playlist_id, 0);
    }

    /// Calcula un índice aleatorio dentro del número total de canciones.
    pub(super) fn indice_aleatorio(total: usize) -> usize {
        if total == 0 {
            return 0;
        }
        use std::time::{SystemTime, UNIX_EPOCH};
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as usize)
            .unwrap_or(0);
        seed % total
    }

    /// Selecciona la siguiente canción según aleatorio y repetición.
    /// Devuelve `None` cuando la lista debe detenerse.
    pub(super) fn indice_siguiente(&self, total: usize) -> Option<usize> {
        if total == 0 {
            return None;
        }
        match self.modo_repeticion {
            ModoRepeticion::UnaSola => Some(self.indice_reproduciendo),
            _ => {
                if self.shuffle {
                    let mut idx = Self::indice_aleatorio(total);
                    if total > 1 && idx == self.indice_reproduciendo {
                        idx = (idx + 1) % total;
                    }
                    Some(idx)
                } else {
                    let next = self.indice_reproduciendo + 1;
                    if next < total {
                        Some(next)
                    } else if self.modo_repeticion == ModoRepeticion::TodaLaLista {
                        Some(0)
                    } else {
                        None
                    }
                }
            }
        }
    }

    pub(super) fn siguiente_cancion(&mut self) {
        if let Some(pid) = self.playlist_reproduciendo {
            let total = self
                .playlists
                .iter()
                .find(|p| p.id == Some(pid))
                .map(|p| p.media_ids.len())
                .unwrap_or(0);
            if let Some(idx) = self.indice_siguiente(total) {
                self.indice_reproduciendo = idx;
                self.cargar_cancion_de_playlist(pid, idx);
            }
        }
    }

    pub(super) fn anterior_cancion(&mut self) {
        if let Some(pid) = self.playlist_reproduciendo {
            if self.indice_reproduciendo > 0 {
                self.indice_reproduciendo -= 1;
            }
            self.cargar_cancion_de_playlist(pid, self.indice_reproduciendo);
        }
    }

    pub(super) fn salir_de_playlist(&mut self) {
        self.playlist_reproduciendo = None;
        self.indice_reproduciendo = 0;
        self.url_input.clear();
        if let Some(rep) = &self.reproductor {
            rep.detener();
        }
        self.estado = EstadoReproduccion::Inactivo;
        self.posicion_base = 0.0;
        self.tiempo_inicio_play = None;
        self.duracion_actual = 0.0;
        self.seek_pos = 0.0;
    }

    // ===== Descargas y sincronización WebSocket =====

    pub(super) fn iniciar_descarga(&mut self, origen: OrigenCarga) {
        let url = self.url_input.clone();
        let binarios = match &self.binarios {
            Some(b) => b.clone(),
            None => {
                self.mensaje_error = Some("Binarios no listos.".into());
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let r = descargar_audio(&url, &binarios).map(|a| (a, origen));
            let _ = tx.send(r);
        });
        self.rx_descarga = Some(rx);
        self.estado = EstadoReproduccion::Descargando;
        self.mensaje_error = None;
        if origen != OrigenCarga::Biblioteca {
            self.ultimo_media_id = None;
        }
        self.posicion_base = 0.0;
        self.tiempo_inicio_play = None;
        self.seek_pos = 0.0;
    }

    pub(super) fn poll_descarga(&mut self) {
        if let Some(rx) = &self.rx_descarga {
            match rx.try_recv() {
                Ok(Ok((audio, origen))) => {
                    self.titulo_actual = Some(audio.titulo.clone());
                    if let Some(rep) = &self.reproductor {
                        match rep.reproducir(&audio.bytes) {
                            Ok(_) => {
                                self.estado = EstadoReproduccion::Reproduciendo;
                                self.tiempo_inicio_play = Some(Instant::now());
                                self.duracion_actual = audio.duracion_segundos.unwrap_or(0) as f64;
                                self.posicion_base = 0.0;
                                self.seek_pos = 0.0;
                                println!("🎵 Reproduciendo: {}", audio.titulo);
                            }
                            Err(e) => {
                                self.mensaje_error = Some(e);
                                self.estado = EstadoReproduccion::Inactivo;
                            }
                        }
                    }

                    if matches!(origen, OrigenCarga::Remoto) {
                        if let Some((pos, play)) = self.pending_seek.take() {
                            self.buscar_posicion(pos);
                            if let Some(rep) = &self.reproductor {
                                if play {
                                    rep.reanudar();
                                    self.tiempo_inicio_play = Some(Instant::now());
                                    self.estado = EstadoReproduccion::Reproduciendo;
                                } else {
                                    rep.pausar();
                                    self.tiempo_inicio_play = None;
                                    self.estado = EstadoReproduccion::Pausado;
                                }
                            }
                        }
                    }

                    if matches!(origen, OrigenCarga::Local | OrigenCarga::Biblioteca) {
                        if origen == OrigenCarga::Local {
                            if let Some(mongo) = self.mongo.clone() {
                                let url_original = self.url_input.clone();
                                let titulo = audio.titulo.clone();
                                let duracion = audio.duracion_segundos;
                                let url_guardada = url_original.clone();
                                let (tx_media, rx_media) = mpsc::channel();
                                crate::runtime().spawn(async move {
                                    let item = MediaItem {
                                        id: None,
                                        titulo,
                                        url_original: url_guardada.clone(),
                                        duracion_segundos: duracion,
                                        fuente: "youtube".to_string(),
                                    };
                                    let _ = tx_media
                                        .send((url_guardada, mongo.insertar_media(item).await));
                                });
                                self.rx_media_insertado = Some(rx_media);
                            }
                        }
                        if self.estado_ws == EstadoWs::Conectado {
                            let url = self.url_input.clone();
                            self.enviar_evento_ws(EventoControl::TrackChange { url });
                        }
                    }

                    self.rx_descarga = None;
                }
                Ok(Err(e)) => {
                    self.mensaje_error = Some(e);
                    self.estado = EstadoReproduccion::Inactivo;
                    self.rx_descarga = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.rx_descarga = None;
                }
            }
        }

        // Avanza la lista cuando termina una canción, respetando sus preferencias.
        if let Some(rep) = &self.reproductor {
            if self.estado == EstadoReproduccion::Reproduciendo && rep.esta_vacio() {
                self.posicion_base = 0.0;
                self.tiempo_inicio_play = None;
                self.estado = EstadoReproduccion::Inactivo;

                let mut avanzado = false;
                if let Some(pid) = self.playlist_reproduciendo {
                    let total = self
                        .playlists
                        .iter()
                        .find(|p| p.id == Some(pid))
                        .map(|p| p.media_ids.len())
                        .unwrap_or(0);
                    if let Some(idx) = self.indice_siguiente(total) {
                        self.indice_reproduciendo = idx;
                        self.cargar_cancion_de_playlist(pid, idx);
                        avanzado = true;
                    }
                }

                if !avanzado {
                    self.playlist_reproduciendo = None;
                    self.indice_reproduciendo = 0;
                }
            }
        }
    }
}
