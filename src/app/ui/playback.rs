// ===== Controles de reproducción y acciones del reproductor =====
use super::skin::format_tiempo_points;
use super::*;

impl RustTuneApp {
    /// Dibuja los controles, el estado, la cola y la biblioteca del reproductor.
    pub(super) fn ui_reproduccion(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("FUENTE / URL").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.horizontal(|ui| {
            let input_width = ancho_entrada_con_boton(ui, 64.0);
            ui.add_sized(
                egui::vec2(input_width, 22.0),
                egui::TextEdit::singleline(&mut self.url_input).hint_text("https://..."),
            );
            let puede_cargar = self.binarios_listos
                && matches!(self.estado, EstadoReproduccion::Inactivo)
                && !self.url_input.trim().is_empty();
            if ui
                .add_enabled(puede_cargar, egui::Button::new("CARGAR"))
                .clicked()
            {
                self.iniciar_descarga(OrigenCarga::Local);
            }
        });

        ui.horizontal(|ui| {
            let estado = match self.estado {
                EstadoReproduccion::Inactivo => "DETENIDO",
                EstadoReproduccion::Descargando => "DESCARGANDO",
                EstadoReproduccion::Reproduciendo => "REPRODUCIENDO",
                EstadoReproduccion::Pausado => "EN PAUSA",
            };
            ui.label(egui::RichText::new(estado).color(egui::Color32::from_rgb(220, 48, 54)));
            if !self.binarios_listos {
                ui.label("INICIANDO HERRAMIENTAS...");
            }
        });

        if self.estado == EstadoReproduccion::Descargando {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Descargando audio...");
            });
        }
        if self.rx_cargar_media_playlist.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Cargando canción de la lista...");
            });
        }

        if self.duracion_actual > 0.0
            && matches!(
                self.estado,
                EstadoReproduccion::Reproduciendo | EstadoReproduccion::Pausado
            )
        {
            if !self.arrastrando_seek {
                self.seek_pos = self.posicion_actual().min(self.duracion_actual);
            }
            ui.horizontal(|ui| {
                ui.label(format_tiempo_points(self.posicion_actual()));
                let slider_width = (ui.available_width() - 76.0).max(0.0);
                let response = ui.add_sized(
                    egui::vec2(slider_width, 18.0),
                    egui::Slider::new(&mut self.seek_pos, 0.0..=self.duracion_actual)
                        .show_value(false),
                );
                ui.label(format_tiempo_points(self.duracion_actual));
                self.arrastrando_seek = response.dragged();
                if response.drag_stopped() {
                    self.buscar_posicion(self.seek_pos);
                    if self.estado_ws == EstadoWs::Conectado {
                        self.enviar_evento_ws(EventoControl::Seek {
                            posicion_segundos: self.seek_pos,
                        });
                    }
                }
            });
        }

        egui::Frame::new()
            .fill(egui::Color32::from_rgb(8, 8, 8))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 22, 28)))
            .corner_radius(egui::CornerRadius::ZERO)
            .inner_margin(egui::Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("VOL").color(egui::Color32::from_rgb(220, 48, 54)),
                    );
                    let mut vol_pct = self.volumen * 100.0;
                    let slider_w = (ui.available_width() - 42.0).max(0.0);
                    let resp = ui.add_sized(
                        egui::vec2(slider_w, 18.0),
                        egui::Slider::new(&mut vol_pct, 0.0..=100.0).show_value(false),
                    );
                    if resp.changed() {
                        self.volumen = (vol_pct / 100.0).clamp(0.0, 1.0);
                        if let Some(rep) = &self.reproductor {
                            rep.set_volume(self.volumen);
                        }
                    }
                    ui.label(format!("{:>3.0}%", self.volumen * 100.0));
                });

                ui.horizontal(|ui| {
                    let color_activo = egui::Color32::from_rgb(220, 48, 54);
                    let color_inactivo = egui::Color32::from_rgb(149, 149, 149);
                    let aleatorio = egui::RichText::new("ALEATORIO").color(if self.shuffle {
                        color_activo
                    } else {
                        color_inactivo
                    });
                    if ui.selectable_label(self.shuffle, aleatorio).clicked() {
                        self.shuffle = !self.shuffle;
                    }
                    let repetir = egui::RichText::new(self.modo_repeticion.etiqueta()).color(
                        if self.modo_repeticion != ModoRepeticion::Ninguno {
                            color_activo
                        } else {
                            color_inactivo
                        },
                    );
                    if ui
                        .selectable_label(false, repetir)
                        .on_hover_text("Cambiar modo de repetición")
                        .clicked()
                    {
                        self.modo_repeticion = self.modo_repeticion.siguiente_estado();
                    }
                });
            });

        if self.playlist_seleccionada.is_none() {
            ui.separator();
            let etiqueta_biblioteca = if self.biblioteca_abierta {
                "BIBLIOTECA ▲"
            } else {
                "BIBLIOTECA ▼"
            };
            if ui.button(etiqueta_biblioteca).clicked() {
                self.biblioteca_abierta = !self.biblioteca_abierta;
            }
            if self.biblioteca_abierta {
                self.ui_catalogo(ui);
            }
        }

        if let Some(playlist_id) = self.playlist_reproduciendo {
            let nombre = self
                .playlists
                .iter()
                .find(|playlist| playlist.id == Some(playlist_id))
                .map(|playlist| playlist.nombre.clone())
                .unwrap_or_else(|| "LISTA".to_string());
            ui.separator();
            ui.label(
                egui::RichText::new(format!("COLA // {nombre}"))
                    .color(egui::Color32::from_rgb(220, 48, 54)),
            );
            if self.medias_playlist_id != Some(playlist_id) || self.rx_medias_playlist.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("CARGANDO CANCIONES...");
                });
            } else if self.medias_playlist_actual.is_empty() {
                ui.label("LA LISTA NO TIENE CANCIONES.");
            } else {
                let canciones = self.medias_playlist_actual.clone();
                egui::Frame::new()
                    .fill(egui::Color32::BLACK)
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(72, 72, 72)))
                    .corner_radius(egui::CornerRadius::ZERO)
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("gothamp-queue", playlist_id))
                            .max_height(5.0 * QUEUE_ROW_HEIGHT)
                            .auto_shrink([false, false])
                            .show_rows(ui, QUEUE_ROW_HEIGHT, canciones.len(), |ui, row_range| {
                                for indice in row_range {
                                    let (_, titulo) = &canciones[indice];
                                    let actual = indice == self.indice_reproduciendo
                                        && self.playlist_reproduciendo == Some(playlist_id);
                                    let color = if actual {
                                        egui::Color32::WHITE
                                    } else {
                                        egui::Color32::from_rgb(220, 48, 54)
                                    };
                                    let marca = if actual { " " } else { " " };
                                    let texto = egui::RichText::new(format!(
                                        "{:02}  {} {}",
                                        indice + 1,
                                        marca,
                                        titulo
                                    ))
                                    .color(color);
                                    let response = ui.add_sized(
                                        egui::vec2(ui.available_width(), 18.0),
                                        egui::Button::new(texto).frame(false),
                                    );
                                    if response.clicked() {
                                        self.indice_reproduciendo = indice;
                                        self.cargar_cancion_de_playlist(playlist_id, indice);
                                    }
                                }
                            });
                    });
            }
            ui.horizontal(|ui| {
                if ui.button("SALIR").clicked() {
                    self.salir_de_playlist();
                }
            });
        }
    }

    /// Ejecuta la acción asociada al botón del reproductor.
    pub(super) fn accion_boton_skin(&mut self, index: usize) {
        match index {
            0 => self.anterior_cancion(),
            1 => match self.estado {
                EstadoReproduccion::Pausado => {
                    if let Some(rep) = &self.reproductor {
                        rep.reanudar();
                    }
                    self.tiempo_inicio_play = Some(Instant::now());
                    self.estado = EstadoReproduccion::Reproduciendo;
                    if self.estado_ws == EstadoWs::Conectado {
                        self.enviar_evento_ws(EventoControl::Play {
                            posicion_segundos: self.posicion_actual(),
                        });
                    }
                }
                EstadoReproduccion::Inactivo
                    if !self.url_input.trim().is_empty() && self.binarios_listos =>
                {
                    self.iniciar_descarga(OrigenCarga::Local);
                }
                _ => {}
            },
            2 => {
                if self.estado == EstadoReproduccion::Reproduciendo {
                    if let Some(rep) = &self.reproductor {
                        rep.pausar();
                    }
                    if let Some(t) = self.tiempo_inicio_play.take() {
                        self.posicion_base += t.elapsed().as_secs_f64();
                    }
                    self.estado = EstadoReproduccion::Pausado;
                    if self.estado_ws == EstadoWs::Conectado {
                        self.enviar_evento_ws(EventoControl::Pause {
                            posicion_segundos: self.posicion_actual(),
                        });
                    }
                }
            }
            3 => {
                if let Some(rep) = &self.reproductor {
                    rep.detener();
                }
                self.estado = EstadoReproduccion::Inactivo;
                self.posicion_base = 0.0;
                self.tiempo_inicio_play = None;
                self.duracion_actual = 0.0;
                self.seek_pos = 0.0;
            }
            4 => self.siguiente_cancion(),
            _ => {}
        }
    }
}
