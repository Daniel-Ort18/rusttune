// ===== Inicialización y seguimiento de servicios externos =====
use super::*;

impl RustTuneApp {
    // ===== Finalización de conexiones e inicialización =====
    pub(super) fn poll_setup(&mut self) {
        let Some(rx) = &self.rx_setup else { return };
        match rx.try_recv() {
            Ok(Ok(r)) => {
                self.binarios = Some(r);
                self.binarios_listos = true;
                self.rx_setup = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_setup = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_setup = None;
            }
        }
    }

    pub(super) fn poll_mongo(&mut self) {
        let Some(rx) = &self.rx_mongo else { return };
        match rx.try_recv() {
            Ok(Ok(c)) => {
                self.mongo = Some(c);
                self.mongo_listo = true;
                self.rx_mongo = None;
                self.cargar_playlists();
                self.cargar_medias_catalogo();
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_mongo = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_mongo = None;
            }
        }
    }

    pub(super) fn poll_supabase(&mut self) {
        let Some(rx) = &self.rx_supabase else { return };
        match rx.try_recv() {
            Ok(Ok(c)) => {
                self.supabase = Some(c);
                self.supabase_listo = true;
                self.rx_supabase = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.rx_supabase = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx_supabase = None;
            }
        }
    }

    pub(super) fn poll_usuario(&mut self) {
        let Some(rx) = &self.rx_usuario else { return };
        match rx.try_recv() {
            Ok(Ok(Some(user))) => {
                self.usuario_id = Some(user.id);
                self.username_input = user.username;
                self.password_input.clear();
                self.estado_usuario = EstadoUsuario::Identificado;
                self.mensaje_error = None;
                self.rx_usuario = None;
            }
            Ok(Ok(None)) => {
                self.password_input.clear();
                self.rx_usuario = None;
            }
            Ok(Err(e)) => {
                self.mensaje_error = Some(format!("Error: {e}"));
                self.estado_usuario = EstadoUsuario::SinIdentificar;
                self.rx_usuario = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.estado_usuario = EstadoUsuario::SinIdentificar;
                self.rx_usuario = None;
            }
        }
    }
}
