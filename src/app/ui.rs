// ===== Interfaz de usuario y renderizado de pantallas =====
use super::skin::{
    actualizar_zoom_responsivo, configurar_visuales_gothamp, decodificar_bmp, format_tiempo,
    format_tiempo_points, id_corto,
};
use super::*;

impl eframe::App for RustTuneApp {
    // ===== Actualización de interfaz y tareas pendientes =====
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.cargar_skin(&ctx);
        configurar_visuales_gothamp(&ctx);
        actualizar_zoom_responsivo(&ctx, self.panel_abierto);

        let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
        let toggle_fullscreen = ctx.input(|input| input.key_pressed(egui::Key::F11));
        let exit_fullscreen = fullscreen
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if toggle_fullscreen || exit_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }

        self.poll_setup();
        self.poll_mongo();
        self.poll_supabase();
        self.poll_usuario();
        self.poll_ws();
        self.poll_crear_sesion();
        self.poll_invitar_guest();
        self.poll_descarga();
        self.poll_playlists();
        self.poll_crear_playlist();
        self.poll_agregar_a_playlist();
        self.poll_eliminar_playlist();
        self.poll_media_insertado();
        self.poll_agregar_por_url();
        self.poll_cargar_media_playlist();
        self.poll_medias_playlist();
        self.poll_quitar_de_playlist();
        self.poll_sesiones_periodico();
        self.poll_sesiones_resultado();
        self.poll_aceptar_invitacion();
        self.poll_rechazar_invitacion();
        self.poll_eliminar_sesion();
        self.sync_periodico_host();
        ctx.request_repaint_after(Duration::from_millis(250));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let available = ui.available_rect_before_wrap();
                let inner_rect = egui::Rect::from_min_max(
                    available.min + egui::vec2(FRAME_LEFT_WIDTH, FRAME_VERTICAL_WIDTH),
                    available.max - egui::vec2(FRAME_RIGHT_WIDTH, FRAME_VERTICAL_WIDTH),
                );
                let panel_height = if self.panel_abierto {
                    SKIN_HEIGHT
                } else {
                    PLAYER_HEIGHT
                };
                let size = egui::vec2(
                    SKIN_WIDTH.min(inner_rect.width()),
                    panel_height.min(inner_rect.height()),
                );
                let origin = inner_rect.min + (inner_rect.size() - size) * 0.5;
                let skin_rect = egui::Rect::from_min_size(origin, size);
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("gothamp-responsive-layout")
                        .max_rect(skin_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_width(SKIN_WIDTH);
                        self.ui_skin_player(ui);
                        if self.panel_abierto {
                            self.ui_playlist_workspace(ui);
                        }
                    },
                );
            });

        if self.altura_panel_aplicada != self.panel_abierto && !fullscreen {
            let width = ctx.input(|input| {
                input
                    .viewport()
                    .inner_rect
                    .map(|rect| rect.width())
                    .unwrap_or(306.0)
            });
            let panel_height = if self.panel_abierto {
                SKIN_HEIGHT
            } else {
                PLAYER_HEIGHT
            };
            let height = panel_height + FRAME_HEIGHT;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
            self.altura_panel_aplicada = self.panel_abierto;
        }

        let window_border = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            ui.scope_id().with("gothamp-window-border"),
        ));
        let border_rect = ctx.content_rect().shrink(0.5);
        if let Some(texture) = &self.skin_playlist {
            let texture_id = texture.id();
            let uv = |x: f32, y: f32| egui::pos2(x / 280.0, y / 257.0);
            let top_border = egui::Rect::from_min_max(uv(0.0, 1.0), uv(280.0, 2.0));
            let bottom_border = egui::Rect::from_min_max(uv(0.0, 19.0), uv(280.0, 20.0));
            window_border.image(
                texture_id,
                egui::Rect::from_min_max(
                    border_rect.min,
                    egui::pos2(border_rect.max.x, border_rect.min.y + 1.0),
                ),
                top_border,
                egui::Color32::WHITE,
            );
            window_border.image(
                texture_id,
                egui::Rect::from_min_max(
                    egui::pos2(border_rect.min.x, border_rect.max.y - 1.0),
                    border_rect.max,
                ),
                bottom_border,
                egui::Color32::WHITE,
            );

            let left_rail = egui::Rect::from_min_max(uv(0.0, 42.0), uv(11.0, 50.0));
            let right_rail = egui::Rect::from_min_max(uv(36.0, 42.0), uv(51.0, 50.0));
            let left_handle = egui::Rect::from_min_max(uv(0.0, 50.0), uv(11.0, 65.0));
            let right_handle = egui::Rect::from_min_max(uv(36.0, 50.0), uv(51.0, 65.0));
            let left_width = FRAME_LEFT_WIDTH;
            let right_width = FRAME_RIGHT_WIDTH;
            let rail_top = border_rect.min.y + 1.0;
            let rail_bottom = border_rect.max.y - 1.0;
            let mut y = rail_top;
            while y < rail_bottom {
                let height = 8.0_f32.min(rail_bottom - y);
                let left_rect = egui::Rect::from_min_size(
                    egui::pos2(border_rect.min.x, y),
                    egui::vec2(left_width, height),
                );
                let right_rect = egui::Rect::from_min_size(
                    egui::pos2(border_rect.max.x - right_width, y),
                    egui::vec2(right_width, height),
                );
                window_border.image(texture_id, left_rect, left_rail, egui::Color32::WHITE);
                window_border.image(texture_id, right_rect, right_rail, egui::Color32::WHITE);
                y += height;
            }

            let middle = border_rect.center().y;
            window_border.image(
                texture_id,
                egui::Rect::from_min_size(
                    egui::pos2(border_rect.min.x, middle - 7.5),
                    egui::vec2(left_width, 15.0),
                ),
                left_handle,
                egui::Color32::WHITE,
            );
            window_border.image(
                texture_id,
                egui::Rect::from_min_size(
                    egui::pos2(border_rect.max.x - right_width, middle - 7.5),
                    egui::vec2(right_width, 15.0),
                ),
                right_handle,
                egui::Color32::WHITE,
            );
        }
    }
}

impl RustTuneApp {
    // ===== Navegación entre paneles y recursos visuales =====
    pub(super) fn alternar_pestana(&mut self, tab: PanelTab) {
        (self.panel_tab, self.panel_abierto) =
            siguiente_estado_pestana(self.panel_tab, self.panel_abierto, tab);
    }

    pub(super) fn abrir_pestana(&mut self, tab: PanelTab) {
        self.panel_tab = tab;
        self.panel_abierto = true;
    }

    pub(super) fn cargar_skin(&mut self, ctx: &egui::Context) {
        if self.skin_main.is_none() {
            let image = decodificar_bmp(include_bytes!("../../assets/gothamp/main.bmp"), false)
                .expect("El fondo principal de Gothamp debe ser un BMP válido");
            self.skin_main =
                Some(ctx.load_texture("gothamp-main", image, egui::TextureOptions::NEAREST));
        }
        if self.skin_buttons.is_none() {
            let image = decodificar_bmp(include_bytes!("../../assets/gothamp/cbuttons.bmp"), true)
                .expect("Los botones de Gothamp deben ser un BMP válido");
            self.skin_buttons =
                Some(ctx.load_texture("gothamp-buttons", image, egui::TextureOptions::NEAREST));
        }
        if self.skin_playlist.is_none() {
            let image = decodificar_bmp(include_bytes!("../../assets/gothamp/pledit.bmp"), false)
                .expect("La ventana de playlist de Gothamp debe ser un BMP válido");
            self.skin_playlist =
                Some(ctx.load_texture("gothamp-playlist", image, egui::TextureOptions::NEAREST));
        }
    }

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
                        ui.horizontal(|ui| {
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
                            ui.colored_label(egui::Color32::from_rgb(226, 49, 56), error);
                        } else {
                            ui.label(
                                egui::RichText::new("RUSTTUNE")
                                    .color(egui::Color32::from_rgb(149, 149, 149)),
                            );
                        }
                    });
            });
    }

    pub(super) fn ui_reproduccion(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("FUENTE / URL").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.horizontal(|ui| {
            let input_width = (ui.available_width() - 54.0).max(80.0);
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
                let slider_width = (ui.available_width() - 42.0).max(80.0);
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
                    let slider_w = (ui.available_width() - 38.0).max(45.0);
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

    pub(super) fn ui_compartida_tab(&mut self, ui: &mut egui::Ui) {
        if self.estado_usuario != EstadoUsuario::Identificado {
            ui.label("IDENTIFÍCATE PARA USAR LA ESCUCHA COMPARTIDA.");
            if ui.button("IR A CUENTA").clicked() {
                self.abrir_pestana(PanelTab::Cuenta);
            }
            return;
        }

        if !self.invitaciones_pendientes.is_empty() {
            ui.label(
                egui::RichText::new("INVITACIONES").color(egui::Color32::from_rgb(220, 48, 54)),
            );
            for invitation in self.invitaciones_pendientes.clone() {
                ui.horizontal(|ui| {
                    let id = invitation.id.to_string();
                    ui.label(format!("{}...", &id[..8]));
                    if ui
                        .add_enabled(
                            self.rx_aceptar_invitacion.is_none(),
                            egui::Button::new("ACEPTAR"),
                        )
                        .clicked()
                    {
                        self.aceptar_invitacion(invitation.id);
                    }
                    if ui
                        .add_enabled(
                            self.rx_rechazar_invitacion.is_none(),
                            egui::Button::new("RECHAZAR"),
                        )
                        .clicked()
                    {
                        self.rechazar_invitacion(invitation.id);
                    }
                });
            }
            ui.separator();
        }

        if self.supabase_listo {
            self.ui_sesiones_existentes(ui);
            ui.separator();
        } else {
            ui.label("SUPABASE NO DISPONIBLE.");
        }

        if self.mongo_listo {
            self.ui_escucha_compartida(ui);
        } else {
            ui.label("MONGODB NO DISPONIBLE.");
        }
    }

    pub(super) fn ui_cuenta_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("SERVICIOS").color(egui::Color32::from_rgb(220, 48, 54)));
        let estado_tools = if self.binarios_listos {
            "HERRAMIENTAS / LISTAS"
        } else if self.rx_setup.is_some() {
            "HERRAMIENTAS / INICIANDO"
        } else {
            "HERRAMIENTAS / NO DISPONIBLES"
        };
        let estado_mongo = if self.mongo_listo {
            "MONGO / CONECTADO"
        } else if self.rx_mongo.is_some() {
            "MONGO / CONECTANDO"
        } else {
            "MONGO / DESCONECTADO"
        };
        let estado_supabase = if self.supabase_listo {
            "SUPABASE / CONECTADO"
        } else if self.rx_supabase.is_some() {
            "SUPABASE / CONECTANDO"
        } else {
            "SUPABASE / DESCONECTADO"
        };
        ui.label(estado_tools);
        ui.label(estado_mongo);
        ui.label(estado_supabase);
        ui.separator();

        match self.estado_usuario {
            EstadoUsuario::SinIdentificar if self.supabase_listo => {
                ui.label(
                    egui::RichText::new("IDENTIFICACIÓN")
                        .color(egui::Color32::from_rgb(220, 48, 54)),
                );
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 104.0).max(80.0);
                    ui.add_sized(
                        egui::vec2(width, 22.0),
                        egui::TextEdit::singleline(&mut self.username_input).hint_text("Nombre"),
                    );
                    let ok = !self.username_input.trim().is_empty();
                    if ui
                        .add_enabled(ok, egui::Button::new("IDENTIFICARME"))
                        .clicked()
                    {
                        self.identificarme();
                    }
                });
            }
            EstadoUsuario::SinIdentificar => {
                ui.label("SUPABASE NO DISPONIBLE; REVISA SUPABASE_URL Y SUPABASE_ANON_KEY.");
            }
            EstadoUsuario::Registrando => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("REGISTRANDO...");
                });
            }
            EstadoUsuario::Identificado => {
                let id = self.usuario_id.map(id_corto).unwrap_or_default();
                ui.label(
                    egui::RichText::new(format!("USUARIO // {}", self.username_input))
                        .color(egui::Color32::from_rgb(220, 48, 54)),
                );
                ui.label(
                    egui::RichText::new(format!("ID // {id}"))
                        .font(egui::FontId::proportional(11.0)),
                );
            }
        }
    }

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

    // ===== Interfaz de administración de listas =====

    pub(super) fn ui_playlists(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("NUEVA LISTA").color(egui::Color32::from_rgb(220, 48, 54)));
        ui.add_sized(
            egui::vec2(ui.available_width(), 21.0),
            egui::TextEdit::singleline(&mut self.nueva_playlist_nombre)
                .hint_text("Nombre de la lista"),
        );
        ui.horizontal(|ui| {
            let desc_width = (ui.available_width() - 52.0).max(80.0);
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
                            self.playlist_seleccionada = p.id;
                            if let Some(id) = p.id {
                                self.cargar_medias_de_playlist(id);
                            }
                        }
                        if ui.button("REPROD.").clicked() {
                            if let Some(id) = p.id {
                                self.reproducir_playlist(id);
                            }
                        }
                        if ui.button("BORRAR").clicked() {
                            if let Some(id) = p.id {
                                self.eliminar_playlist(id);
                            }
                        }
                    });
                });
                ui.separator();
            }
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
            let url_width = (ui.available_width() - 54.0).max(80.0);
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
                                    self.quitar_de_playlist(pid, *mid);
                                }
                            });
                        });
                }
            }
        }
    }

    // ===== Interfaz de sesiones activas =====

    pub(super) fn ui_sesiones_existentes(&mut self, ui: &mut egui::Ui) {
        if self.mis_sesiones.is_empty() {
            ui.label("NO HAY SESIONES ACTIVAS");
            return;
        }
        let clon = self.mis_sesiones.clone();
        for s in &clon {
            ui.horizontal(|ui| {
                let rol = if Some(s.host_id) == self.usuario_id {
                    "ANFITRIÓN"
                } else {
                    "INVITADO"
                };
                let corta = s.id.to_string().chars().take(8).collect::<String>();
                let activa = self.session_id_actual == Some(s.id);
                let etiqueta = if activa {
                    egui::RichText::new(format!("● [{}] {}...", rol, corta))
                        .color(egui::Color32::from_rgb(220, 48, 54))
                } else {
                    egui::RichText::new(format!("○ [{}] {}...", rol, corta))
                };
                ui.label(etiqueta);
                if !activa && ui.button("UNIRSE").clicked() {
                    let es_host = Some(s.host_id) == self.usuario_id;
                    self.conectar_al_ws(s.id, es_host);
                }
                if Some(s.host_id) == self.usuario_id
                    && self.sesion_confirmar_eliminacion != Some(s.id)
                    && ui
                        .add_enabled(
                            self.rx_eliminar_sesion.is_none(),
                            egui::Button::new("ELIMINAR"),
                        )
                        .clicked()
                {
                    self.sesion_confirmar_eliminacion = Some(s.id);
                }
            });
            if self.sesion_confirmar_eliminacion == Some(s.id) {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("¿ELIMINAR?")
                            .color(egui::Color32::from_rgb(220, 48, 54)),
                    );
                    if ui
                        .add_enabled(
                            self.rx_eliminar_sesion.is_none(),
                            egui::Button::new(
                                egui::RichText::new("CONFIRMAR")
                                    .color(egui::Color32::from_rgb(220, 48, 54)),
                            ),
                        )
                        .clicked()
                    {
                        self.eliminar_sesion(s.id);
                    }
                    if ui
                        .add_enabled(
                            self.rx_eliminar_sesion.is_none(),
                            egui::Button::new("CANCELAR"),
                        )
                        .clicked()
                    {
                        self.sesion_confirmar_eliminacion = None;
                    }
                });
            }
        }
        if self.rx_eliminar_sesion.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("ELIMINANDO SESIÓN...");
            });
        }
    }

    // ===== Interfaz de escucha compartida =====

    pub(super) fn ui_escucha_compartida(&mut self, ui: &mut egui::Ui) {
        match self.session_id_actual {
            Some(id) => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("SESIÓN").color(egui::Color32::from_rgb(220, 48, 54)),
                    );
                    ui.label(
                        egui::RichText::new(id.to_string()).font(egui::FontId::proportional(11.0)),
                    );
                });
                ui.horizontal(|ui| {
                    let txt = match self.estado_ws {
                        EstadoWs::Conectado => egui::RichText::new("CONECTADO")
                            .color(egui::Color32::from_rgb(220, 48, 54)),
                        EstadoWs::Conectando => egui::RichText::new("CONECTANDO...")
                            .color(egui::Color32::from_rgb(220, 48, 54)),
                        EstadoWs::Desconectado => {
                            egui::RichText::new("DESCONECTADO").color(egui::Color32::GRAY)
                        }
                    };
                    ui.label(txt);
                    if self.estado_ws != EstadoWs::Desconectado
                        && ui.button("DESCONECTAR").clicked()
                    {
                        self.desconectar_ws();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("INVITAR");
                    let width = (ui.available_width() - 54.0).max(80.0);
                    ui.add_sized(
                        egui::vec2(width, 21.0),
                        egui::TextEdit::singleline(&mut self.guest_username_input)
                            .hint_text("Nombre de usuario"),
                    );
                    let ok = !self.guest_username_input.trim().is_empty()
                        && self.rx_invitar_guest.is_none();
                    if ui.add_enabled(ok, egui::Button::new("ENVIAR")).clicked() {
                        self.invitar_guest();
                    }
                });
            }
            None => {
                let hay = self.playlist_seleccionada.is_some();
                ui.horizontal(|ui| {
                    let txt = if hay {
                        "CREAR SESIÓN"
                    } else {
                        "SELECCIONA UNA LISTA"
                    };
                    if ui.add_enabled(hay, egui::Button::new(txt)).clicked() {
                        self.crear_sesion();
                    }
                    if self.rx_crear_sesion.is_some() {
                        ui.spinner();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("ID DE SESIÓN");
                    let width = (ui.available_width() - 52.0).max(80.0);
                    ui.add_sized(
                        egui::vec2(width, 21.0),
                        egui::TextEdit::singleline(&mut self.session_id_input).hint_text("UUID"),
                    );
                    let ok = Uuid::parse_str(self.session_id_input.trim()).is_ok();
                    if ui.add_enabled(ok, egui::Button::new("UNIRSE")).clicked() {
                        if let Ok(id) = Uuid::parse_str(self.session_id_input.trim()) {
                            self.conectar_al_ws(id, false);
                        }
                    }
                });
            }
        }
    }
}
