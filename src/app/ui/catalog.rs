// ===== Pestaña y operaciones visuales del catálogo =====
use super::*;

impl RustTuneApp {
    /// Dibuja el catálogo y sus controles de edición y eliminación.
    pub(super) fn ui_catalogo(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new("BIBLIOTECA // CATÁLOGO")
                .color(egui::Color32::from_rgb(220, 48, 54)),
        );
        if !self.mongo_listo {
            ui.label("CATÁLOGO NO DISPONIBLE SIN MONGODB.");
        } else {
            let media_seleccionada = self.media_seleccionada_catalogo.and_then(|media_id| {
                self.medias_catalogo
                    .iter()
                    .find(|media| media.id == Some(media_id))
                    .cloned()
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.rx_medias_catalogo.is_none(),
                        egui::Button::new("ACTUALIZAR"),
                    )
                    .clicked()
                {
                    self.cargar_medias_catalogo();
                }
                if let Some(media) = &media_seleccionada {
                    if ui
                        .add_enabled(
                            self.rx_actualizar_media.is_none()
                                && self.media_edicion.is_none()
                                && self.media_confirmar_eliminacion.is_none(),
                            egui::Button::new("EDITAR"),
                        )
                        .clicked()
                    {
                        if let Some(media_id) = media.id {
                            self.media_edicion =
                                Some((media_id, media.titulo.clone(), media.url_original.clone()));
                        }
                    }
                    if ui
                        .add_enabled(
                            self.rx_eliminar_media.is_none()
                                && self.media_edicion.is_none()
                                && self.media_confirmar_eliminacion.is_none(),
                            egui::Button::new("BORRAR"),
                        )
                        .clicked()
                    {
                        self.media_confirmar_eliminacion = media.id;
                    }
                }
                if self.rx_medias_catalogo.is_some() {
                    ui.spinner();
                }
            });

            if let Some(media_id) = self.media_confirmar_eliminacion {
                if self.media_seleccionada_catalogo == Some(media_id) {
                    ui.label("¿BORRAR EL MEDIO Y SUS REFERENCIAS?");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.rx_eliminar_media.is_none(),
                                egui::Button::new("CONFIRMAR"),
                            )
                            .clicked()
                        {
                            self.eliminar_media(media_id);
                        }
                        if ui
                            .add_enabled(
                                self.rx_eliminar_media.is_none(),
                                egui::Button::new("CANCELAR"),
                            )
                            .clicked()
                        {
                            self.media_confirmar_eliminacion = None;
                        }
                    });
                }
            }

            if self.rx_medias_catalogo.is_some() {
                ui.label("CARGANDO CATÁLOGO...");
            } else if self.medias_catalogo.is_empty() {
                ui.label("NO HAY CANCIONES GUARDADAS.");
            } else {
                let current = self.cancion_actual_id();
                let medias = self.medias_catalogo.clone();
                for media in medias {
                    let Some(media_id) = media.id else {
                        continue;
                    };
                    let playing = current == Some(media_id)
                        && matches!(
                            self.estado,
                            EstadoReproduccion::Reproduciendo
                                | EstadoReproduccion::Pausado
                                | EstadoReproduccion::Descargando
                        );
                    let color = if playing {
                        egui::Color32::WHITE
                    } else {
                        egui::Color32::from_rgb(220, 48, 54)
                    };
                    ui.horizontal(|ui| {
                        let radio_enabled = self.media_edicion.is_none();
                        let mut selection_changed = false;
                        ui.add_enabled_ui(radio_enabled, |ui| {
                            selection_changed = ui
                                .radio_value(
                                    &mut self.media_seleccionada_catalogo,
                                    Some(media_id),
                                    "",
                                )
                                .changed();
                        });
                        if selection_changed {
                            self.media_confirmar_eliminacion = None;
                        }
                        egui::Frame::new()
                            .fill(egui::Color32::BLACK)
                            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(72, 22, 28)))
                            .corner_radius(egui::CornerRadius::ZERO)
                            .inner_margin(egui::Margin::symmetric(4, 3))
                            .show(ui, |ui| {
                                let title = egui::RichText::new(
                                    media.titulo.chars().take(30).collect::<String>(),
                                )
                                .color(color);
                                let title_width = (ui.available_width() - 10.0).max(0.0);
                                if ui
                                    .add_sized(
                                        egui::vec2(title_width, 18.0),
                                        egui::Label::new(title).sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    self.reproducir_media_catalogo(media_id);
                                }
                            });
                    });
                    ui.add_space(3.0);
                }
            }
        }

        if let Some((media_id, titulo, url)) = &mut self.media_edicion {
            ui.separator();
            ui.label("EDITAR MEDIO");
            ui.add_sized(
                egui::vec2(ui.available_width(), 20.0),
                egui::TextEdit::singleline(titulo).hint_text("Título"),
            );
            ui.add_sized(
                egui::vec2(ui.available_width(), 20.0),
                egui::TextEdit::singleline(url).hint_text("URL"),
            );
            let id = *media_id;
            let mut save = false;
            let mut cancel = false;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.rx_actualizar_media.is_none(),
                        egui::Button::new("GUARDAR"),
                    )
                    .clicked()
                {
                    save = true;
                }
                if ui
                    .add_enabled(
                        self.rx_actualizar_media.is_none(),
                        egui::Button::new("CANCELAR"),
                    )
                    .clicked()
                {
                    cancel = true;
                }
            });
            if save {
                if let Some((_, titulo, url)) = self.media_edicion.clone() {
                    self.actualizar_media(id, titulo, url);
                }
            } else if cancel {
                self.media_edicion = None;
            }
        }
    }
}
