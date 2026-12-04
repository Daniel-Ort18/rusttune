// ===== Ciclo principal de la interfaz =====
use super::super::skin::{actualizar_zoom_responsivo, configurar_visuales_gothamp};
use super::*;

// ===== Eventos de ventana y tareas de interfaz =====
impl eframe::App for RustTuneApp {
    // ===== Actualización de interfaz y tareas pendientes =====
    /// Actualiza la ventana, procesa tareas pendientes y dibuja su contenido.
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
        self.poll_medias_catalogo();
        self.poll_crear_playlist();
        self.poll_agregar_a_playlist();
        self.poll_eliminar_playlist();
        self.poll_actualizar_media();
        self.poll_eliminar_media();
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
                        ui.set_width(ui.available_width().min(SKIN_WIDTH));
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
