// src/db/supabase.rs
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

/// Cliente de Supabase que usa la API REST (PostgREST).
/// Es barato de clonar (internamente el `reqwest::Client` usa `Arc`).
#[derive(Clone)]
pub struct SupabaseClientWrapper {
    http: Client,
    base_url: String,
    anon_key: String,
}

// ---------- Modelos de datos ----------

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SharedSession {
    pub id: Uuid,
    pub playlist_id: String,
    pub host_id: Uuid,
    pub guest_id: Option<Uuid>,
    pub status: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

impl SupabaseClientWrapper {
    /// Crea el cliente a partir de la URL y la anon key del proyecto.
    pub fn conectar(url: &str, anon_key: &str) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| format!("No se pudo crear el cliente HTTP: {e}"))?;

        Ok(Self {
            http,
            base_url: url.trim_end_matches('/').to_string(),
            anon_key: anon_key.to_string(),
        })
    }

    // ---------- Helpers internos ----------

    fn endpoint(&self, tabla: &str) -> String {
        format!("{}/rest/v1/{}", self.base_url, tabla)
    }

    fn request(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        builder
            .header("apikey", &self.anon_key)
            .header("Authorization", format!("Bearer {}", self.anon_key))
            .header("Content-Type", "application/json")
    }

    async fn manejar_respuesta<T: for<'de> Deserialize<'de>>(
        &self,
        resp: reqwest::Response,
        contexto: &str,
    ) -> Result<T, String> {
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Supabase {contexto} ({status}): {body}"));
        }
        resp.json::<T>()
            .await
            .map_err(|e| format!("Error al parsear respuesta de {contexto}: {e}"))
    }

    // ---------- CRUD `users` ----------

    /// Inserta un usuario y devuelve su id generado por Supabase.
    pub async fn insertar_usuario(&self, username: &str) -> Result<Uuid, String> {
        let resp = self
            .request(self.http.post(self.endpoint("users")))
            .header("Prefer", "return=representation")
            .json(&serde_json::json!({ "username": username }))
            .send()
            .await
            .map_err(|e| format!("Error de red al insertar usuario: {e}"))?;

        let rows: Vec<User> = self
            .manejar_respuesta(resp, "INSERT users")
            .await?;

        rows.into_iter()
            .next()
            .map(|u| u.id)
            .ok_or_else(|| "Supabase no devolvió el usuario insertado".to_string())
    }

    /// Busca un usuario por username. Devuelve `None` si no existe.
    pub async fn buscar_usuario_por_username(
        &self,
        username: &str,
    ) -> Result<Option<User>, String> {
        let url = format!("{}?username=eq.{}&select=*", self.endpoint("users"), username);
        let resp = self
            .request(self.http.get(url))
            .send()
            .await
            .map_err(|e| format!("Error de red al buscar usuario: {e}"))?;

        let rows: Vec<User> = self
            .manejar_respuesta(resp, "SELECT users")
            .await?;
        Ok(rows.into_iter().next())
    }

    // ---------- CRUD `shared_sessions` ----------

    /// Crea una nueva sesión de escucha compartida.
    pub async fn crear_sesion(
        &self,
        playlist_id: &str,
        host_id: Uuid,
    ) -> Result<Uuid, String> {
        let resp = self
            .request(self.http.post(self.endpoint("shared_sessions")))
            .header("Prefer", "return=representation")
            .json(&serde_json::json!({
                "playlist_id": playlist_id,
                "host_id": host_id,
            }))
            .send()
            .await
            .map_err(|e| format!("Error de red al crear sesión: {e}"))?;

        let rows: Vec<SharedSession> = self
            .manejar_respuesta(resp, "INSERT shared_sessions")
            .await?;

        rows.into_iter()
            .next()
            .map(|s| s.id)
            .ok_or_else(|| "Supabase no devolvió la sesión creada".to_string())
    }

        /// Asigna un guest y pone status='invited' (notificación pendiente).
    pub async fn asignar_guest(&self, session_id: Uuid, guest_id: Uuid) -> Result<(), String> {
        let url = format!("{}?id=eq.{}", self.endpoint("shared_sessions"), session_id);
        let resp = self.request(self.http.patch(url))
            .json(&serde_json::json!({ "guest_id": guest_id, "status": "invited" }))
            .send().await.map_err(|e| format!("Error de red: {e}"))?;
        if !resp.status().is_success() {
            let s = resp.status(); let b = resp.text().await.unwrap_or_default();
            return Err(format!("Supabase PATCH invite ({s}): {b}"));
        }
        Ok(())
    }

    /// Lista las sesiones activas donde el usuario es host o guest.
    pub async fn listar_sesiones_usuario(&self, user_id: Uuid) -> Result<Vec<SharedSession>, String> {
        let url = format!(
            "{}?or=(host_id.eq.{},guest_id.eq.{})&status=eq.active&select=*&order=created_at.desc",
            self.endpoint("shared_sessions"), user_id, user_id
        );
        let resp = self.request(self.http.get(url)).send().await
            .map_err(|e| format!("Error de red: {e}"))?;
        self.manejar_respuesta(resp, "SELECT sessions").await
    }

    /// Lista las invitaciones pendientes (status='invited') para el usuario.
    pub async fn listar_invitaciones_pendientes(&self, user_id: Uuid) -> Result<Vec<SharedSession>, String> {
        let url = format!(
            "{}?guest_id=eq.{}&status=eq.invited&select=*",
            self.endpoint("shared_sessions"), user_id
        );
        let resp = self.request(self.http.get(url)).send().await
            .map_err(|e| format!("Error de red: {e}"))?;
        self.manejar_respuesta(resp, "SELECT invitations").await
    }

    /// Acepta una invitación: status → 'active'.
    pub async fn aceptar_invitacion(&self, session_id: Uuid) -> Result<(), String> {
        let url = format!("{}?id=eq.{}", self.endpoint("shared_sessions"), session_id);
        let resp = self.request(self.http.patch(url))
            .json(&serde_json::json!({ "status": "active" }))
            .send().await.map_err(|e| format!("Error de red: {e}"))?;
        if !resp.status().is_success() {
            let s = resp.status(); let b = resp.text().await.unwrap_or_default();
            return Err(format!("Supabase PATCH accept ({s}): {b}"));
        }
        Ok(())
    }

    /// Rechaza una invitación: status → 'cancelled' y limpia guest_id.
    pub async fn rechazar_invitacion(&self, session_id: Uuid) -> Result<(), String> {
        let url = format!("{}?id=eq.{}", self.endpoint("shared_sessions"), session_id);
        let resp = self.request(self.http.patch(url))
            .json(&serde_json::json!({ "status": "cancelled", "guest_id": serde_json::Value::Null }))
            .send().await.map_err(|e| format!("Error de red: {e}"))?;
        if !resp.status().is_success() {
            let s = resp.status(); let b = resp.text().await.unwrap_or_default();
            return Err(format!("Supabase PATCH reject ({s}): {b}"));
        }
        Ok(())
    }
    }