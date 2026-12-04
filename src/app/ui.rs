// ===== Interfaz de usuario y renderizado de pantallas =====
use super::*;
mod account;
mod catalog;
mod frame;
mod playback;
mod playlists;
mod sharing;
mod shell;

impl RustTuneApp {
    // ===== Navegación común entre pestañas =====

    /// Cambia la pestaña o cierra el panel si ya está seleccionada.
    fn alternar_pestana(&mut self, tab: PanelTab) {
        (self.panel_tab, self.panel_abierto) =
            siguiente_estado_pestana(self.panel_tab, self.panel_abierto, tab);
    }

    /// Selecciona una pestaña y mantiene abierto el panel.
    pub(super) fn abrir_pestana(&mut self, tab: PanelTab) {
        self.panel_tab = tab;
        self.panel_abierto = true;
    }
}

/// Calcula el ancho disponible para una entrada junto a su botón.
fn ancho_entrada_con_boton(ui: &egui::Ui, ancho_boton: f32) -> f32 {
    (ui.available_width() - ancho_boton - ui.spacing().item_spacing.x).max(0.0)
}

/// Traduce errores técnicos en mensajes claros para la interfaz.
fn mensaje_usuario_del_error(error: &str) -> String {
    let lower = error.to_lowercase();

    if lower.contains("invalid login credentials")
        || lower.contains("invalid_credentials")
        || lower.contains("invalid_grant")
    {
        return "El correo o la contraseña no son correctos.".into();
    }
    if lower.contains("email_not_confirmed") || lower.contains("email not confirmed") {
        return "Confirma tu correo antes de iniciar sesión.".into();
    }
    if lower.contains("user already registered") || lower.contains("already exists") {
        return "Ya existe una cuenta o elemento con esos datos.".into();
    }
    if lower.contains("duplicate key")
        || lower.contains("unique constraint")
        || lower.contains("23505")
        || lower.contains("e11000")
    {
        return "Ya existe un elemento con ese nombre. Elige otro e inténtalo de nuevo.".into();
    }
    if lower.contains("row-level security")
        || lower.contains("permission denied")
        || lower.contains("42501")
        || lower.contains("403 forbidden")
    {
        return "No tienes permisos para completar esta acción. Revisa tu cuenta e inténtalo de nuevo."
            .into();
    }
    if lower.contains("invalid jwt")
        || lower.contains("token expired")
        || lower.contains("jwt expired")
    {
        return "Tu sesión venció. Inicia sesión de nuevo.".into();
    }

    if lower.starts_with("error cargando el catálogo") {
        return "No se pudo cargar el catálogo. Comprueba la conexión con MongoDB.".into();
    }
    if lower.starts_with("error cargando canciones") {
        return "No se pudieron cargar las canciones de la lista. Comprueba la conexión con MongoDB."
            .into();
    }
    if lower.starts_with("error actualizando medio")
        || lower.starts_with("no se pudo guardar el medio")
    {
        return "No se pudieron guardar los cambios. Comprueba la conexión con MongoDB.".into();
    }
    if lower.starts_with("error eliminando medio") || lower.starts_with("error eliminando canción")
    {
        return "No se pudo eliminar la canción. Comprueba la conexión con MongoDB.".into();
    }
    if lower.starts_with("error al cargar desde la lista") {
        return "No se pudo cargar la canción de la lista. Comprueba que siga disponible.".into();
    }
    if lower.starts_with("error aceptando") {
        return "No se pudo aceptar la invitación. Comprueba que siga vigente e inténtalo de nuevo."
            .into();
    }
    if lower.starts_with("error rechazando") {
        return "No se pudo responder a la invitación. Inténtalo de nuevo.".into();
    }
    if lower.starts_with("error eliminando sesión") {
        return "No se pudo eliminar la sesión compartida. Inténtalo de nuevo.".into();
    }
    if lower.starts_with("error websocket") {
        return "No se pudo conectar a la escucha compartida. Comprueba la dirección del servidor y tu conexión."
            .into();
    }
    if lower.contains("times new roman") {
        return "No se pudo cargar Times New Roman. Revisa que la fuente esté instalada en Windows."
            .into();
    }
    if lower.contains(".env") || lower.contains("environment variable") {
        return "No se pudo leer la configuración. Revisa el archivo de configuración e inténtalo de nuevo."
            .into();
    }

    if lower.contains("no devolvió título") {
        return "No se pudo obtener la información de la canción. Comprueba que el enlace sea válido y accesible."
            .into();
    }
    if lower.contains("[pyi-") || lower.contains("yt-dlp") || lower.contains("ffmpeg") {
        return "No se pudieron iniciar las herramientas de audio. Reinicia RustTune y comprueba tu conexión."
            .into();
    }
    if lower.contains("supabase") || lower.contains("auth/") {
        return "No se pudo completar la operación de cuenta o sesión. Comprueba tu conexión e inténtalo de nuevo."
            .into();
    }
    if lower.contains("mongodb") || lower.contains("mongo") {
        return "No se pudo completar la operación de la biblioteca. Comprueba que MongoDB esté disponible."
            .into();
    }

    let contiene_detalle_tecnico = [
        "error:",
        "status code",
        "status",
        "http ",
        "code",
        "code=",
        "exception",
        "traceback",
        "os error",
        "failed",
        "stack backtrace",
        "panic",
        ":\\",
    ]
    .iter()
    .any(|marca| lower.contains(marca));
    if lower.starts_with("error") || contiene_detalle_tecnico {
        return "Ocurrió un problema al completar la operación. Inténtalo de nuevo; si continúa, revisa la conexión a los servicios."
            .into();
    }

    error.to_string()
}

#[cfg(test)]
mod error_message_tests {
    use super::mensaje_usuario_del_error;

    #[test]
    fn technical_audio_errors_are_shown_as_plain_language() {
        let message = mensaje_usuario_del_error(
            "yt-dlp no devolvió título. Detalles: [PYI-19976:ERROR] Could not load PyInstaller's embedded PKG archive",
        );
        assert!(message.contains("enlace"));
        assert!(!message.contains("PYI"));
        assert!(!message.contains("PyInstaller"));
    }

    #[test]
    fn authentication_errors_are_translated() {
        assert_eq!(
            mensaje_usuario_del_error(r#"Supabase SIGN IN (400): {"code":"invalid_credentials"}"#),
            "El correo o la contraseña no son correctos."
        );
    }

    #[test]
    fn unclassified_error_codes_are_hidden() {
        let message = mensaje_usuario_del_error("Error: request failed (status=502)");
        assert!(!message.contains("502"));
        assert!(!message.contains("status"));
        assert!(message.contains("Inténtalo de nuevo"));
    }

    #[test]
    fn clear_validation_messages_are_preserved() {
        assert_eq!(
            mensaje_usuario_del_error("Completa correo y contraseña."),
            "Completa correo y contraseña."
        );
    }
}
