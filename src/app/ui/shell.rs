// ===== Navegación, reproductor compacto y panel principal =====
use super::skin::{decodificar_bmp, format_tiempo, format_tiempo_points};
use super::*;

impl RustTuneApp {
    /// Carga una sola vez las texturas del reproductor y las listas.
    pub(super) fn cargar_skin(&mut self, ctx: &egui::Context) {
        if self.skin_main.is_none() {
            let image = decodificar_bmp(include_bytes!("../../../assets/gothamp/main.bmp"), false)
                .expect("El fondo principal de Gothamp debe ser un BMP válido");
            self.skin_main =
                Some(ctx.load_texture("gothamp-main", image, egui::TextureOptions::NEAREST));
        }
        if self.skin_buttons.is_none() {
            let image =
                decodificar_bmp(include_bytes!("../../../assets/gothamp/cbuttons.bmp"), true)
                    .expect("Los botones de Gothamp deben ser un BMP válido");
            self.skin_buttons =
                Some(ctx.load_texture("gothamp-buttons", image, egui::TextureOptions::NEAREST));
        }
        if self.skin_playlist.is_none() {
            let image =
                decodificar_bmp(include_bytes!("../../../assets/gothamp/pledit.bmp"), false)
                    .expect("La ventana de playlist de Gothamp debe ser un BMP válido");
            self.skin_playlist =
                Some(ctx.load_texture("gothamp-playlist", image, egui::TextureOptions::NEAREST));
        }
    }

    /// Dibuja el reproductor compacto, sus controles y accesos rápidos.
    pub(super) fn ui_skin_player(&mut self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(275.0, 116.0), egui::Sense::hover());
        let Some(main) = &self.skin_main else { return };
        let painter = ui.painter_at(rect);
        painter.image(
            main.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        let title = self
            .titulo_actual
            .as_deref()
            .or_else(|| self.url_input.rsplit('/').next())
            .filter(|part| !part.is_empty())
            .unwrap_or("RUSTTUNE // GOTHAMP");
        painter.text(
            rect.min + egui::vec2(114.0, 30.0),
            egui::Align2::LEFT_CENTER,
            title.chars().take(50).collect::<String>(),
            egui::FontId::proportional(8.0),
            egui::Color32::from_rgb(220, 48, 54),
        );
        let playback_tab_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(181.0, 51.0), egui::vec2(24.0, 24.0));
        if ui
            .interact(
                playback_tab_rect,
                ui.scope_id().with("gothamp-playback-tab"),
                egui::Sense::click(),
            )
            .on_hover_text("Reproducción")
            .clicked()
        {
            self.alternar_pestana(PanelTab::Reproduccion);
        }
        painter.text(
            rect.min + egui::vec2(59.0, 40.0),
            egui::Align2::LEFT_CENTER,
            format!(
                "{}\n{}",
                format_tiempo(self.posicion_actual()),
                format_tiempo_points(self.duracion_actual)
            ),
            egui::FontId::proportional(12.0),
            egui::Color32::from_rgb(225, 225, 225),
        );

        if let Some(buttons_id) = self.skin_buttons.as_ref().map(egui::TextureHandle::id) {
            let mut action = None;
            for (index, x) in [11.0, 42.0, 73.0, 105.0, 137.0, 167.0]
                .into_iter()
                .enumerate()
            {
                let button_rect = egui::Rect::from_min_size(
                    rect.min + egui::vec2(x, 86.0),
                    egui::vec2(22.0, 18.0),
                );
                let response = ui.interact(
                    button_rect,
                    ui.scope_id().with(("gothamp-button", index)),
                    egui::Sense::click(),
                );
                let row = if response.hovered() || response.is_pointer_button_down_on() {
                    1.0
                } else {
                    0.0
                };
                let uv = egui::Rect::from_min_max(
                    egui::pos2(index as f32 * 22.0 / 133.0, row * 0.5),
                    egui::pos2((index as f32 * 22.0 + 22.0) / 133.0, (row + 1.0) * 0.5),
                );
                painter.image(buttons_id, button_rect, uv, egui::Color32::WHITE);
                if response.clicked() {
                    action = Some(index);
                }
            }
            if let Some(index) = action {
                self.accion_boton_skin(index);
            }
        }

        let close_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(263.0, 0.0), egui::vec2(12.0, 13.0));
        if ui
            .interact(
                close_rect,
                ui.scope_id().with("gothamp-close"),
                egui::Sense::click(),
            )
            .clicked()
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let drag_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(20.0, 0.0), egui::vec2(228.0, 15.0));
        let drag = ui.interact(
            drag_rect,
            ui.scope_id().with("gothamp-drag"),
            egui::Sense::drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let fullscreen = ui
            .ctx()
            .input(|input| input.viewport().fullscreen.unwrap_or(false));
        let fullscreen_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(249.0, 0.0), egui::vec2(13.0, 13.0));
        let fullscreen_response = ui.interact(
            fullscreen_rect,
            ui.scope_id().with("gothamp-fullscreen"),
            egui::Sense::click(),
        );
        let icon = fullscreen_rect.shrink(3.0);
        let icon_stroke = egui::Stroke::new(0.0, egui::Color32::from_rgb(220, 48, 54));
        ui.painter()
            .line_segment([icon.left_top(), icon.right_top()], icon_stroke);
        ui.painter()
            .line_segment([icon.right_top(), icon.right_bottom()], icon_stroke);
        ui.painter()
            .line_segment([icon.right_bottom(), icon.left_bottom()], icon_stroke);
        ui.painter()
            .line_segment([icon.left_bottom(), icon.left_top()], icon_stroke);
        let fullscreen_response = fullscreen_response.on_hover_text(if fullscreen {
            "Salir de pantalla completa (F11)"
        } else {
            "Pantalla completa (F11)"
        });
        if fullscreen_response.clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }

        let account_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(260.0, 87.0), egui::vec2(24.0, 24.0));
        if ui
            .interact(
                account_rect,
                ui.scope_id().with("gothamp-account-shortcut"),
                egui::Sense::click(),
            )
            .on_hover_text("Cuenta")
            .clicked()
        {
            self.alternar_pestana(PanelTab::Cuenta);
        }

        let add_track_rect =
            egui::Rect::from_min_size(rect.min + egui::vec2(167.0, 85.0), egui::vec2(22.0, 22.0));
        let add_track_response = ui
            .interact(
                add_track_rect,
                ui.scope_id().with("gothamp-add-current-track"),
                egui::Sense::click(),
            )
            .on_hover_text("Añadir la canción actual a la lista seleccionada");
        if add_track_response.clicked() {
            self.agregar_cancion_actual_a_lista();
        }

        for (index, x) in [189.0, 214.0].into_iter().enumerate() {
            let panel_rect =
                egui::Rect::from_min_size(rect.min + egui::vec2(x, 87.0), egui::vec2(22.0, 18.0));
            let response = ui.interact(
                panel_rect,
                ui.scope_id().with(("gothamp-panel", index)),
                egui::Sense::click(),
            );
            let response = response.on_hover_text(if index == 0 {
                "Listas"
            } else {
                "Escucha compartida"
            });
            if response.clicked() {
                let tab = if index == 0 {
                    PanelTab::Playlists
                } else {
                    PanelTab::Compartida
                };
                self.alternar_pestana(tab);
            }
        }
    }

    /// Dibuja el panel expandido y enruta la pestaña seleccionada.
    pub(super) fn ui_playlist_workspace(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(egui::Color32::BLACK)
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 92, 92)))
            .corner_radius(egui::CornerRadius::ZERO)
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                let (header_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 20.0),
                    egui::Sense::hover(),
                );
                if let Some(texture) = &self.skin_playlist {
                    ui.painter().image(
                        texture.id(),
                        header_rect,
                        egui::Rect::from_min_max(
                            egui::pos2(0.0, 0.0),
                            egui::pos2(header_rect.width() / 280.0, 20.0 / 257.0),
                        ),
                        egui::Color32::WHITE,
                    );
                    let title_patch = egui::Rect::from_min_size(
                        header_rect.min + egui::vec2(58.0, 0.0),
                        egui::vec2(38.0, 20.0),
                    );
                    ui.painter().image(
                        texture.id(),
                        title_patch,
                        egui::Rect::from_min_max(
                            egui::pos2(5.0 / 280.0, 0.0),
                            egui::pos2(35.0 / 280.0, 20.0 / 257.0),
                        ),
                        egui::Color32::WHITE,
                    );
                    let title = match self.panel_tab {
                        PanelTab::Reproduccion => "REPRODUCCION",
                        PanelTab::Playlists => "LISTAS",
                        PanelTab::Compartida => "ESCUCHA COMPARTIDA",
                        PanelTab::Cuenta => "CUENTA",
                    };
                    ui.painter().text(
                        title_patch.center(),
                        egui::Align2::CENTER_CENTER,
                        title,
                        egui::FontId::proportional(8.0),
                        egui::Color32::WHITE,
                    );
                }

                egui::Frame::new()
                    .fill(egui::Color32::BLACK)
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(116, 22, 29)))
                    .corner_radius(egui::CornerRadius::ZERO)
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (tab, label) in [
                                (PanelTab::Reproduccion, "REPRODUCCION"),
                                (PanelTab::Playlists, "LISTAS"),
                                (PanelTab::Compartida, "COMPARTIR"),
                                (PanelTab::Cuenta, "CUENTA"),
                            ] {
                                let selected = self.panel_tab == tab;
                                if ui.selectable_label(selected, label).clicked() {
                                    self.alternar_pestana(tab);
                                }
                            }
                        });
                        ui.separator();

                        let scroll_max_height = (ui.available_height() - 42.0).max(120.0);
                        egui::ScrollArea::vertical()
                            .max_height(scroll_max_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.panel_tab {
                                PanelTab::Reproduccion => self.ui_reproduccion(ui),
                                PanelTab::Playlists => self.ui_playlist_tab(ui),
                                PanelTab::Compartida => self.ui_compartida_tab(ui),
                                PanelTab::Cuenta => self.ui_cuenta_tab(ui),
                            });

                        ui.separator();
                        if let Some(error) = &self.mensaje_error {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(mensaje_usuario_del_error(error))
                                        .color(egui::Color32::from_rgb(226, 49, 56)),
                                )
                                .wrap(),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new("RUSTTUNE")
                                    .color(egui::Color32::from_rgb(149, 149, 149)),
                            );
                        }
                    });
            });
    }
}
