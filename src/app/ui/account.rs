// ===== Pestaña de cuenta y configuración de servicios =====
use super::skin::id_corto;
use super::*;

impl RustTuneApp {
    /// Dibuja la configuración de servicios y la cuenta del usuario.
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

        ui.label(
            egui::RichText::new("SERVICIO DE ESCUCHA").color(egui::Color32::from_rgb(220, 48, 54)),
        );
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.ws_usar_local, true, "LOCAL");
            ui.radio_value(&mut self.ws_usar_local, false, "DOMINIO");
        });
        if self.ws_usar_local {
            self.asegurar_servidor_local();
            ui.label(format!(
                "WS // 127.0.0.1:{} (solo este equipo)",
                self.ws_local_port
            ));
        } else {
            ui.add_sized(
                egui::vec2(ui.available_width(), 22.0),
                egui::TextEdit::singleline(&mut self.ws_dominio_url)
                    .hint_text("wss://tu-dominio.example"),
            );
            if !self.ws_dominio_url.trim().starts_with("wss://") {
                ui.colored_label(
                    egui::Color32::from_rgb(220, 48, 54),
                    "EL DOMINIO DEBE USAR WSS://",
                );
            }
        }
        ui.add(egui::Label::new("La selección se aplica al crear o unirse a una sesión.").wrap());
        ui.separator();

        match self.estado_usuario {
            EstadoUsuario::SinIdentificar if self.supabase_listo => {
                ui.label(
                    egui::RichText::new(if self.modo_registro {
                        "CREAR CUENTA"
                    } else {
                        "INICIAR SESIÓN"
                    })
                    .color(egui::Color32::from_rgb(220, 48, 54)),
                );
                ui.add_sized(
                    egui::vec2(ui.available_width(), 22.0),
                    egui::TextEdit::singleline(&mut self.email_input).hint_text("Correo"),
                );
                ui.add_sized(
                    egui::vec2(ui.available_width(), 22.0),
                    egui::TextEdit::singleline(&mut self.password_input)
                        .password(true)
                        .hint_text("Contraseña"),
                );
                if self.modo_registro {
                    ui.add_sized(
                        egui::vec2(ui.available_width(), 22.0),
                        egui::TextEdit::singleline(&mut self.username_input)
                            .hint_text("Nombre de usuario"),
                    );
                } else {
                    ui.add_sized(
                        egui::vec2(ui.available_width(), 22.0),
                        egui::TextEdit::singleline(&mut self.username_input)
                            .hint_text("Nombre si aún no tienes perfil"),
                    );
                }
                let mut identificar = false;
                let mut cambiar_modo = false;
                ui.horizontal(|ui| {
                    let listo = !self.email_input.trim().is_empty()
                        && !self.password_input.is_empty()
                        && (!self.modo_registro || !self.username_input.trim().is_empty());
                    let accion = if self.modo_registro {
                        "REGISTRAR"
                    } else {
                        "ENTRAR"
                    };
                    if ui.add_enabled(listo, egui::Button::new(accion)).clicked() {
                        identificar = true;
                    }
                    if ui
                        .button(if self.modo_registro {
                            "YA TENGO CUENTA"
                        } else {
                            "CREAR CUENTA"
                        })
                        .clicked()
                    {
                        cambiar_modo = true;
                    }
                });
                if cambiar_modo {
                    self.modo_registro = !self.modo_registro;
                    self.mensaje_error = None;
                }
                if identificar {
                    self.identificarme();
                }
            }
            EstadoUsuario::SinIdentificar => {
                ui.label("SUPABASE NO DISPONIBLE; REVISA SUPABASE_URL Y SUPABASE_ANON_KEY.");
            }
            EstadoUsuario::Registrando => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("AUTENTICANDO...");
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
                if ui.button("CERRAR SESIÓN").clicked() {
                    self.cerrar_sesion_usuario();
                }
            }
        }
    }
}
