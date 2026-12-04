// ===== Pestaña y controles de escucha compartida =====
use super::*;

impl RustTuneApp {
    /// Muestra invitaciones y herramientas de escucha compartida.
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

    // ===== Interfaz de sesiones activas =====

    /// Dibuja las sesiones activas y sus acciones disponibles.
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

    /// Dibuja los controles para crear, unirse o invitar a una sesión.
    pub(super) fn ui_escucha_compartida(&mut self, ui: &mut egui::Ui) {
        match self.session_id_actual {
            Some(id) => {
                ui.label(egui::RichText::new("SESIÓN").color(egui::Color32::from_rgb(220, 48, 54)));
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(id.to_string()).font(egui::FontId::proportional(11.0)),
                    )
                    .wrap(),
                );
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
                    let width = ancho_entrada_con_boton(ui, 62.0);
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
                    let width = ancho_entrada_con_boton(ui, 62.0);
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
