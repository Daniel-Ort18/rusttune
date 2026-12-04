// ===== Identidad, invitaciones y sesiones compartidas =====
use super::*;

impl RustTuneApp {
    // ===== Consulta periódica de sesiones e invitaciones =====

    pub(super) fn poll_sesiones_periodico(&mut self) {
        if self.estado_usuario != EstadoUsuario::Identificado {
            return;
        }
        if self.rx_listar_sesiones.is_some() {
            return;
        }
        let Some(sb) = self.supabase.clone() else {
            return;
        };
        let Some(uid) = self.usuario_id else { return };
        let ahora = Instant::now();
        let debe = self
            .ultimo_poll_sesiones
            .map_or(true, |t| ahora.duration_since(t) >= Duration::from_secs(3));
        if !debe {
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let sesiones = sb.listar_sesiones_usuario(uid).await?;
                let invs = sb.listar_invitaciones_pendientes(uid).await?;
                Ok::<(Vec<SharedSession>, Vec<SharedSession>), String>((sesiones, invs))
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_listar_sesiones = Some(rx);
        self.ultimo_poll_sesiones = Some(ahora);
    }

    pub(super) fn poll_sesiones_resultado(&mut self) {
        let Some(rx) = &self.rx_listar_sesiones else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok((s, i))) => {
                self.mis_sesiones = s;
                self.invitaciones_pendientes = i;
                self.rx_listar_sesiones = None;
            }
            Ok(Err(e)) => {
                eprintln!("Poll sesiones: {e}");
                self.rx_listar_sesiones = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_listar_sesiones = None;
            }
        }
    }

    pub(super) fn aceptar_invitacion(&mut self, session_id: Uuid) {
        let Some(sb) = self.supabase.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = sb.aceptar_invitacion(session_id).await.map(|_| session_id);
            let _ = tx.send(r);
        });
        self.rx_aceptar_invitacion = Some(rx);
    }

    pub(super) fn poll_aceptar_invitacion(&mut self) {
        let Some(rx) = &self.rx_aceptar_invitacion else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(sid)) => {
                self.invitaciones_pendientes.retain(|i| i.id != sid);
                self.rx_aceptar_invitacion = None;
                self.conectar_al_ws(sid, false);
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error aceptando: {e}"));
                self.rx_aceptar_invitacion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_aceptar_invitacion = None;
            }
        }
    }

    pub(super) fn rechazar_invitacion(&mut self, session_id: Uuid) {
        let Some(sb) = self.supabase.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = sb.rechazar_invitacion(session_id).await.map(|_| session_id);
            let _ = tx.send(r);
        });
        self.rx_rechazar_invitacion = Some(rx);
    }

    pub(super) fn poll_rechazar_invitacion(&mut self) {
        let Some(rx) = &self.rx_rechazar_invitacion else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(sid)) => {
                self.invitaciones_pendientes.retain(|i| i.id != sid);
                self.rx_rechazar_invitacion = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error rechazando: {e}"));
                self.rx_rechazar_invitacion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_rechazar_invitacion = None;
            }
        }
    }

    pub(super) fn eliminar_sesion(&mut self, session_id: Uuid) {
        if self.rx_eliminar_sesion.is_some() {
            return;
        }
        let (Some(sb), Some(host_id)) = (self.supabase.clone(), self.usuario_id) else {
            return;
        };
        if !self
            .mis_sesiones
            .iter()
            .any(|session| session.id == session_id && session.host_id == host_id)
        {
            return;
        }

        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let result = sb
                .eliminar_sesion(session_id, host_id)
                .await
                .map(|()| session_id);
            let _ = tx.send(result);
        });
        self.rx_eliminar_sesion = Some(rx);
    }

    pub(super) fn poll_eliminar_sesion(&mut self) {
        let Some(rx) = &self.rx_eliminar_sesion else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(session_id)) => {
                self.mis_sesiones.retain(|session| session.id != session_id);
                self.sesion_confirmar_eliminacion = None;
                self.rx_eliminar_sesion = None;
                if self.session_id_actual == Some(session_id) {
                    self.desconectar_ws();
                }
                self.rx_listar_sesiones = None;
                self.ultimo_poll_sesiones = None;
            }
            Ok(Err(error)) => {
                self.mensaje_error = Some(format!("Error eliminando sesión: {error}"));
                self.rx_eliminar_sesion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_eliminar_sesion = None;
            }
        }
    }

    pub(super) fn poll_ws(&mut self) {
        self.poll_conexion_ws();
        let mut eventos = Vec::new();
        if let Some(rx) = &self.rx_ws {
            while let Ok(m) = rx.try_recv() {
                eventos.push(m);
            }
        }
        let Some(mi_id) = self.usuario_id else { return };
        for msg in eventos {
            if msg.sender_id == mi_id {
                continue;
            }
            match msg.evento {
                EventoControl::Play { posicion_segundos } => {
                    if let Some(rep) = &self.reproductor {
                        rep.reanudar();
                        self.tiempo_inicio_play = Some(Instant::now());
                        self.posicion_base = posicion_segundos;
                        self.estado = EstadoReproduccion::Reproduciendo;
                    }
                }
                EventoControl::Pause { posicion_segundos } => {
                    if let Some(rep) = &self.reproductor {
                        rep.pausar();
                        self.posicion_base = posicion_segundos;
                        self.tiempo_inicio_play = None;
                        self.estado = EstadoReproduccion::Pausado;
                    }
                }
                EventoControl::Seek { posicion_segundos } => {
                    self.buscar_posicion(posicion_segundos);
                }
                EventoControl::TrackChange { url } => {
                    println!("🎵 Cambio de pista remoto: {url}");
                    self.url_input = url;
                    self.pending_seek = Some((0.0, true));
                    self.iniciar_descarga(OrigenCarga::Remoto);
                }
                EventoControl::SyncState {
                    url,
                    position_seconds,
                    is_playing,
                } => {
                    let misma = url
                        .as_ref()
                        .map(|u| u == self.url_input.trim())
                        .unwrap_or(false);
                    if !misma {
                        if let Some(u) = url {
                            self.url_input = u;
                            self.pending_seek = Some((position_seconds, is_playing));
                            self.iniciar_descarga(OrigenCarga::Remoto);
                        }
                    } else {
                        let drift = (self.posicion_actual() - position_seconds).abs();
                        if drift > 1.0 {
                            self.buscar_posicion(position_seconds);
                        }
                        if let Some(rep) = &self.reproductor {
                            if is_playing && self.estado != EstadoReproduccion::Reproduciendo {
                                rep.reanudar();
                                self.tiempo_inicio_play = Some(Instant::now());
                                self.estado = EstadoReproduccion::Reproduciendo;
                            } else if !is_playing
                                && self.estado == EstadoReproduccion::Reproduciendo
                            {
                                rep.pausar();
                                self.posicion_base = position_seconds;
                                self.tiempo_inicio_play = None;
                                self.estado = EstadoReproduccion::Pausado;
                            }
                        }
                    }
                }
            }
        }
    }

    pub(super) fn enviar_evento_ws(&self, evento: EventoControl) {
        let (Some(c), Some(id)) = (&self.cliente_ws, self.usuario_id) else {
            return;
        };
        c.enviar(id, evento);
    }

    pub(super) fn crear_sesion(&mut self) {
        let Some(sb) = self.supabase.clone() else {
            return;
        };
        let Some(host_id) = self.usuario_id else {
            return;
        };
        let Some(pid) = self.playlist_seleccionada else {
            self.mensaje_error = Some("Selecciona una lista de reproducción.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = sb.crear_sesion(&pid.to_hex(), host_id).await;
            let _ = tx.send(r);
        });
        self.rx_crear_sesion = Some(rx);
    }

    pub(super) fn poll_crear_sesion(&mut self) {
        let Some(rx) = &self.rx_crear_sesion else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(id)) => {
                println!("🎬 Sesión creada: {id}");
                self.session_id_actual = Some(id);
                self.rx_crear_sesion = None;
                self.conectar_al_ws(id, true);
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_crear_sesion = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_crear_sesion = None;
            }
        }
    }

    pub(super) fn conectar_al_ws(&mut self, session_id: Uuid, es_host: bool) {
        let Some(supabase) = self.supabase.clone() else {
            self.mensaje_error = Some("Supabase no está conectado.".into());
            return;
        };
        let server_url = if self.ws_usar_local {
            self.asegurar_servidor_local();
            format!("ws://127.0.0.1:{}", self.ws_local_port)
        } else {
            let url = self.ws_dominio_url.trim();
            if !url.starts_with("wss://") {
                self.mensaje_error = Some("La URL del dominio debe comenzar con wss://.".into());
                return;
            }
            url.to_string()
        };
        self.es_host = es_host;
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let token = supabase.access_token().await?;
                crate::shared::client::conectar(session_id, &server_url, &token).await
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_conexion_ws = Some(rx);
        self.session_id_actual = Some(session_id);
        self.estado_ws = EstadoWs::Conectando;
    }

    pub(super) fn asegurar_servidor_local(&mut self) {
        if self.ws_local_server_started {
            return;
        }
        let port = self.ws_local_port;
        crate::runtime().spawn(async move {
            if let Err(error) = crate::shared::server::iniciar_servidor(port).await {
                eprintln!("Error servidor WebSocket local: {error}");
            }
        });
        self.ws_local_server_started = true;
    }

    pub(super) fn poll_conexion_ws(&mut self) {
        let Some(rx) = &self.rx_conexion_ws else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok((cliente, rx_recv))) => {
                println!("🔌 Conectado al WebSocket");
                self.cliente_ws = Some(cliente);
                self.rx_ws = Some(rx_recv);
                self.estado_ws = EstadoWs::Conectado;
                self.rx_conexion_ws = None;
                if self.es_host {
                    let url = if self.url_input.trim().is_empty() {
                        None
                    } else {
                        Some(self.url_input.clone())
                    };
                    self.enviar_evento_ws(EventoControl::SyncState {
                        url,
                        position_seconds: self.posicion_actual(),
                        is_playing: self.estado == EstadoReproduccion::Reproduciendo,
                    });
                }
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error WebSocket: {e}"));
                self.estado_ws = EstadoWs::Desconectado;
                self.session_id_actual = None;
                self.rx_conexion_ws = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.estado_ws = EstadoWs::Desconectado;
                self.rx_conexion_ws = None;
            }
        }
    }

    pub(super) fn desconectar_ws(&mut self) {
        self.cliente_ws = None;
        self.rx_ws = None;
        self.session_id_actual = None;
        self.estado_ws = EstadoWs::Desconectado;
        self.es_host = false;
        self.last_sync = None;
    }

    pub(super) fn invitar_guest(&mut self) {
        let Some(sb) = self.supabase.clone() else {
            return;
        };
        let Some(sid) = self.session_id_actual else {
            return;
        };
        let username = self.guest_username_input.trim().to_string();
        if username.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = async {
                let user = sb
                    .buscar_usuario_por_username(&username)
                    .await?
                    .ok_or_else(|| format!("Usuario '{username}' no existe"))?;
                sb.asignar_guest(sid, user.id).await
            }
            .await;
            let _ = tx.send(r);
        });
        self.rx_invitar_guest = Some(rx);
    }

    pub(super) fn poll_invitar_guest(&mut self) {
        let Some(rx) = &self.rx_invitar_guest else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(())) => {
                println!("✅ Invitación enviada");
                self.guest_username_input.clear();
                self.rx_invitar_guest = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_invitar_guest = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_invitar_guest = None;
            }
        }
    }

    pub(super) fn identificarme(&mut self) {
        let Some(sb) = self.supabase.clone() else {
            return;
        };
        let username = self.username_input.trim().to_string();
        let email = self.email_input.trim().to_string();
        let password = self.password_input.clone();
        if email.is_empty() || password.is_empty() || (self.modo_registro && username.is_empty()) {
            self.mensaje_error = Some(
                "Completa correo y contraseña; el nombre es obligatorio al registrarte.".into(),
            );
            return;
        }
        let modo_registro = self.modo_registro;
        let (tx, rx) = mpsc::channel();
        crate::runtime().spawn(async move {
            let r = if modo_registro {
                sb.registrar_cuenta(&email, &password, &username).await
            } else {
                sb.iniciar_sesion(&email, &password, &username)
                    .await
                    .map(Some)
            };
            let _ = tx.send(r);
        });
        self.rx_usuario = Some(rx);
        self.estado_usuario = EstadoUsuario::Registrando;
        self.mensaje_error = None;
    }

    pub(super) fn cerrar_sesion_usuario(&mut self) {
        if let Some(supabase) = &self.supabase {
            supabase.cerrar_sesion();
        }
        self.desconectar_ws();
        self.usuario_id = None;
        self.username_input.clear();
        self.email_input.clear();
        self.password_input.clear();
        self.mis_sesiones.clear();
        self.invitaciones_pendientes.clear();
        self.estado_usuario = EstadoUsuario::SinIdentificar;
        self.ultimo_poll_sesiones = None;
    }
}
