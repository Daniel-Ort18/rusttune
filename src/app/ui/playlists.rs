// ===== Pestaña y administración de listas de reproducción =====
use super::*;

impl RustTuneApp {
    /// Muestra listas cuando la cuenta y MongoDB están disponibles.
    pub(super) fn ui_playlist_tab(&mut self, ui: &mut egui::Ui) {
        if self.estado_usuario != EstadoUsuario::Identificado {
            ui.label("IDENTIFÍCATE PARA VER TUS LISTAS.");
            if ui.button("IR A CUENTA").clicked() {
                self.abrir_pestana(PanelTab::Cuenta);
            }
        } else if !self.mongo_listo {
            ui.label("MONGODB NO DISPONIBLE.");
            ui.label("Comprueba la conexión y MONGODB_URI.");
        } else {
            self.ui_playlists(ui);
        }
    }

    // ===== Interfaz de administración de listas =====

    /// Dibuja la creación, selección y edición de listas de reproducción.
    pub(super) fn ui_playlists(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("NUEVA LISTA").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.add_sized(
            egui::vec2(ui.available_width(), 21.0),
            egui::TextEdit::singleline(&mut self.nueva_playlist_nombre)
                .hint_text("Nombre de la lista"),
        );
        ui.horizontal(|ui| {
            let desc_width = ancho_entrada_con_boton(ui, 58.0);
            ui.add_sized(
                egui::vec2(desc_width, 21.0),
                egui::TextEdit::singleline(&mut self.nueva_playlist_desc).hint_text("Descripción"),
            );
            let ok =
                !self.nueva_playlist_nombre.trim().is_empty() && self.rx_crear_playlist.is_none();
            if ui.add_enabled(ok, egui::Button::new("CREAR")).clicked() {
                self.crear_playlist();
            }
            if self.rx_crear_playlist.is_some() {
                ui.spinner();
            }
        });

        if self.playlists.is_empty() {
            ui.label("NO HAY LISTAS");
        } else {
            let clon = self.playlists.clone();
            for p in &clon {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let title = p.nombre.chars().take(14).collect::<String>();
                        ui.label(
                            egui::RichText::new(format!(
                                "{:02} canciones - {}",
                                p.media_ids.len(),
                                title
                            ))
                            .color(egui::Color32::from_rgb(201, 193, 193)),
                        );
                    });
                    ui.horizontal(|ui| {
                        let sel = self.playlist_seleccionada == p.id;
                        if ui.selectable_label(sel, "ELEGIR").clicked() {
                            if sel {
                                self.playlist_seleccionada = None;
                                self.medias_playlist_actual.clear();
                                self.medias_playlist_id = None;
                            } else {
                                self.playlist_seleccionada = p.id;
                                if let Some(id) = p.id {
                                    self.cargar_medias_de_playlist(id);
                                }
                            }
                        }
                        if ui.button("REPROD.").clicked() {
                            if let Some(id) = p.id {
                                self.reproducir_playlist(id);
                            }
                        }
                        if ui.button("BORRAR").clicked() {
                            if let Some(id) = p.id {
                                self.playlist_confirmar_eliminacion = Some(id);
                            }
                        }
                    });
                    if let Some(id) = p.id {
                        if self.playlist_confirmar_eliminacion == Some(id) {
                            ui.vertical(|ui| {
                                ui.label("¿CÓMO TRATAR LOS MEDIOS HUÉRFANOS?");
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add_enabled(
                                            self.rx_eliminar_playlist.is_none(),
                                            egui::Button::new("CONSERVAR"),
                                        )
                                        .clicked()
                                    {
                                        self.confirmar_eliminar_playlist(id, false);
                                    }
                                    if ui
                                        .add_enabled(
                                            self.rx_eliminar_playlist.is_none(),
                                            egui::Button::new("LIMPIAR"),
                                        )
                                        .on_hover_text(
                                            "Eliminar solo medios que ya no pertenezcan a ninguna lista",
                                        )
                                        .clicked()
                                    {
                                        self.confirmar_eliminar_playlist(id, true);
                                    }
                                    if ui
                                        .add_enabled(
                                            self.rx_eliminar_playlist.is_none(),
                                            egui::Button::new("CANCELAR"),
                                        )
                                        .clicked()
                                    {
                                        self.playlist_confirmar_eliminacion = None;
                                    }
                                });
                            });
                        }
                    }
                });
                ui.separator();
            }
        }
        if self.rx_eliminar_playlist.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("ELIMINANDO LISTA...");
            });
        }

        match (self.playlist_seleccionada, self.cancion_actual_id()) {
            (Some(pid), Some(_)) => {
                let nom = self
                    .playlists
                    .iter()
                    .find(|p| p.id == Some(pid))
                    .map(|p| p.nombre.clone())
                    .unwrap_or_default();
                if ui
                    .button(format!(
                        "AÑADIR ACTUAL A {}",
                        nom.chars().take(12).collect::<String>()
                    ))
                    .clicked()
                {
                    self.agregar_cancion_actual_a_lista();
                }
            }
            (None, _) => {
                ui.label("SELECCIONA UNA LISTA PARA AÑADIR");
            }
            (_, None) => {
                ui.label("REPRODUCE UNA CANCIÓN PARA AÑADIRLA");
            }
        }

        ui.separator();
        ui.label(egui::RichText::new("AÑADIR POR URL").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.horizontal(|ui| {
            let url_width = ancho_entrada_con_boton(ui, 64.0);
            ui.add_sized(
                egui::vec2(url_width, 21.0),
                egui::TextEdit::singleline(&mut self.nueva_url_playlist).hint_text("https://..."),
            );
            let ok = !self.nueva_url_playlist.trim().is_empty()
                && self.playlist_seleccionada.is_some()
                && self.rx_agregar_por_url.is_none()
                && self.binarios_listos;
            if ui.add_enabled(ok, egui::Button::new("AÑADIR")).clicked() {
                if let Some(pid) = self.playlist_seleccionada {
                    let url = self.nueva_url_playlist.trim().to_string();
                    self.agregar_a_playlist_por_url(pid, url);
                }
            }
            if self.rx_agregar_por_url.is_some() {
                ui.spinner();
            }
        });

        // ===== Canciones de la lista seleccionada =====
        if let Some(pid) = self.playlist_seleccionada {
            ui.separator();
            ui.label(
                egui::RichText::new("CANCIONES EN ESTA LISTA")
                    .color(egui::Color32::from_rgb(220, 48, 54)),
            );
            if self.rx_medias_playlist.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cargando canciones...");
                });
            } else if self.medias_playlist_actual.is_empty() {
                ui.label("VACÍA");
            } else {
                let items = self.medias_playlist_actual.clone();
                for (mid, titulo) in &items {
                    egui::Frame::new()
                        .fill(egui::Color32::BLACK)
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(48, 24, 27)))
                        .corner_radius(egui::CornerRadius::ZERO)
                        .inner_margin(egui::Margin::symmetric(3, 1))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let t: String = titulo.chars().take(24).collect();
                                ui.label(
                                    egui::RichText::new(t)
                                        .color(egui::Color32::from_rgb(220, 48, 54)),
                                );
                                let puede_quitar = self.rx_quitar_de_playlist.is_none();
                                if ui
                                    .add_enabled(puede_quitar, egui::Button::new("X"))
                                    .on_hover_text("Eliminar de la lista")
                                    .clicked()
                                {
                                    self.quitar_media_confirmacion = Some((pid, *mid));
                                }
                            });
                        });
                    if self.quitar_media_confirmacion == Some((pid, *mid)) {
                        ui.vertical(|ui| {
                            ui.label("¿QUITAR DE ESTA LISTA?");
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        self.rx_quitar_de_playlist.is_none(),
                                        egui::Button::new("CONSERVAR MEDIO"),
                                    )
                                    .clicked()
                                {
                                    self.confirmar_quitar_de_playlist(pid, *mid, false);
                                }
                                if ui
                                    .add_enabled(
                                        self.rx_quitar_de_playlist.is_none(),
                                        egui::Button::new("LIMPIAR SI HUÉRFANO"),
                                    )
                                    .clicked()
                                {
                                    self.confirmar_quitar_de_playlist(pid, *mid, true);
                                }
                                if ui
                                    .add_enabled(
                                        self.rx_quitar_de_playlist.is_none(),
                                        egui::Button::new("CANCELAR"),
                                    )
                                    .clicked()
                                {
                                    self.quitar_media_confirmacion = None;
                                }
                            });
                        });
                    }
                }
            }
        }
    }
}
