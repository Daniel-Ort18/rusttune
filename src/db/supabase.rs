use reqwest::{Client, RequestBuilder, Url};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone)]
pub struct SupabaseClientWrapper {
    http: Client,
    base_url: String,
    anon_key: String,
    session: Arc<Mutex<Option<AuthTokens>>>,
}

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

#[derive(Debug, Deserialize)]
struct AuthUser {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct AuthResponse {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    user: Option<AuthUser>,
    #[serde(default)]
    id: Option<Uuid>,
}

struct AuthTokens {
    access_token: String,
    refresh_token: String,
    expires_at: Instant,
}

impl AuthResponse {
    fn user_id(&self) -> Result<Uuid, String> {
        self.user
            .as_ref()
            .map(|user| user.id)
            .or(self.id)
            .ok_or_else(|| "Supabase no devolvió el identificador de usuario.".into())
    }
}

impl SupabaseClientWrapper {
    pub fn conectar(url: &str, anon_key: &str) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|error| format!("No se pudo crear el cliente HTTP: {error}"))?;

        let base_url = url.trim_end_matches('/');
        let parsed_url =
            Url::parse(base_url).map_err(|error| format!("SUPABASE_URL inválida: {error}"))?;
        let local_host = matches!(
            parsed_url.host_str(),
            Some("localhost" | "127.0.0.1" | "::1")
        );
        if parsed_url.scheme() != "https" && !(parsed_url.scheme() == "http" && local_host) {
            return Err("SUPABASE_URL debe usar HTTPS (HTTP solo se permite en localhost).".into());
        }

        Ok(Self {
            http,
            base_url: base_url.to_string(),
            anon_key: anon_key.to_string(),
            session: Arc::new(Mutex::new(None)),
        })
    }

    fn endpoint(&self, table: &str) -> String {
        format!("{}/rest/v1/{table}", self.base_url)
    }

    fn auth_endpoint(&self, path: &str) -> String {
        format!("{}/auth/v1/{path}", self.base_url)
    }

    fn public_request(&self, builder: RequestBuilder) -> RequestBuilder {
        builder
            .header("apikey", &self.anon_key)
            .header("Authorization", format!("Bearer {}", self.anon_key))
            .header("Content-Type", "application/json")
    }

    async fn auth_request(&self, builder: RequestBuilder) -> Result<RequestBuilder, String> {
        self.refresh_session_if_needed().await?;
        let token = self
            .session
            .lock()
            .map_err(|_| "No se pudo acceder al estado de autenticación.".to_string())?
            .as_ref()
            .map(|session| session.access_token.clone())
            .ok_or_else(|| "Inicia sesión antes de usar este servicio.".to_string())?;
        Ok(builder
            .header("apikey", &self.anon_key)
            .bearer_auth(token)
            .header("Content-Type", "application/json"))
    }

    fn guardar_sesion(&self, response: &AuthResponse) -> Result<(), String> {
        if response.access_token.is_empty() || response.refresh_token.is_empty() {
            return Err("Supabase no devolvió una sesión autenticada.".into());
        }
        let expires_at = Instant::now() + Duration::from_secs(response.expires_in.max(60));
        let mut session = self
            .session
            .lock()
            .map_err(|_| "No se pudo guardar la sesión de Supabase.".to_string())?;
        *session = Some(AuthTokens {
            access_token: response.access_token.clone(),
            refresh_token: response.refresh_token.clone(),
            expires_at,
        });
        Ok(())
    }

    async fn refresh_session_if_needed(&self) -> Result<(), String> {
        let refresh_token = {
            let session = self
                .session
                .lock()
                .map_err(|_| "No se pudo acceder al estado de autenticación.".to_string())?;
            let Some(tokens) = session.as_ref() else {
                return Ok(());
            };
            if tokens.expires_at > Instant::now() + Duration::from_secs(60) {
                return Ok(());
            }
            tokens.refresh_token.clone()
        };

        let response = self
            .public_request(
                self.http
                    .post(self.auth_endpoint("token?grant_type=refresh_token")),
            )
            .json(&serde_json::json!({ "refresh_token": refresh_token }))
            .send()
            .await
            .map_err(|error| format!("Error de red al renovar la sesión: {error}"))?;
        let auth: AuthResponse = self.manejar_respuesta(response, "REFRESH TOKEN").await?;
        self.guardar_sesion(&auth)
    }

    pub async fn access_token(&self) -> Result<String, String> {
        self.refresh_session_if_needed().await?;
        self.session
            .lock()
            .map_err(|_| "No se pudo acceder al estado de autenticación.".to_string())?
            .as_ref()
            .map(|session| session.access_token.clone())
            .ok_or_else(|| "Inicia sesión antes de conectarte.".into())
    }

    pub fn cerrar_sesion(&self) {
        if let Ok(mut session) = self.session.lock() {
            *session = None;
        }
    }

    pub async fn registrar_cuenta(
        &self,
        email: &str,
        password: &str,
        username: &str,
    ) -> Result<Option<User>, String> {
        let response = self
            .public_request(self.http.post(self.auth_endpoint("signup")))
            .json(&serde_json::json!({
                "email": email.trim(),
                "password": password,
                "data": { "username": username.trim() }
            }))
            .send()
            .await
            .map_err(|error| format!("Error de red al crear la cuenta: {error}"))?;
        let auth: AuthResponse = self.manejar_respuesta(response, "SIGNUP").await?;

        if auth.access_token.is_empty() {
            return Ok(None);
        }
        let auth_user_id = auth.user_id()?;
        self.guardar_sesion(&auth)?;
        match self.crear_perfil(auth_user_id, username).await {
            Ok(user) => Ok(Some(user)),
            Err(error) => {
                self.cerrar_sesion();
                Err(error)
            }
        }
    }

    pub async fn iniciar_sesion(
        &self,
        email: &str,
        password: &str,
        username_si_falta: &str,
    ) -> Result<User, String> {
        let response = self
            .public_request(
                self.http
                    .post(self.auth_endpoint("token?grant_type=password")),
            )
            .json(&serde_json::json!({
                "email": email.trim(),
                "password": password
            }))
            .send()
            .await
            .map_err(|error| format!("Error de red al iniciar sesión: {error}"))?;
        let auth: AuthResponse = self.manejar_respuesta(response, "SIGN IN").await?;
        let auth_user_id = auth.user_id()?;
        self.guardar_sesion(&auth)?;

        match self.buscar_perfil(auth_user_id).await {
            Ok(Some(user)) => Ok(user),
            Ok(None) if username_si_falta.trim().is_empty() => {
                self.cerrar_sesion();
                Err("Esta cuenta aún no tiene perfil. Proporciona un nombre para crearlo.".into())
            }
            Ok(None) => match self.crear_perfil(auth_user_id, username_si_falta).await {
                Ok(user) => Ok(user),
                Err(error) => {
                    self.cerrar_sesion();
                    Err(error)
                }
            },
            Err(error) => {
                self.cerrar_sesion();
                Err(error)
            }
        }
    }

    async fn buscar_perfil(&self, auth_user_id: Uuid) -> Result<Option<User>, String> {
        let mut url = self.parse_url(&self.endpoint("users"))?;
        url.query_pairs_mut()
            .append_pair("id", &format!("eq.{auth_user_id}"))
            .append_pair("select", "id,username,created_at");
        let response = self
            .auth_request(self.http.get(url))
            .await?
            .send()
            .await
            .map_err(|error| format!("Error de red al consultar el perfil: {error}"))?;
        let users: Vec<User> = self
            .manejar_respuesta(response, "SELECT USER PROFILE")
            .await?;
        Ok(users.into_iter().next())
    }

    async fn crear_perfil(&self, auth_user_id: Uuid, username: &str) -> Result<User, String> {
        let username = username.trim();
        if username.is_empty() {
            return Err("El nombre de usuario no puede estar vacío.".into());
        }
        let response = self
            .auth_request(self.http.post(self.endpoint("users")))
            .await?
            .header("Prefer", "return=representation")
            .json(&serde_json::json!({
                "id": auth_user_id,
                "username": username
            }))
            .send()
            .await
            .map_err(|error| format!("Error de red al crear el perfil: {error}"))?;
        let mut users: Vec<User> = self
            .manejar_respuesta(response, "INSERT USER PROFILE")
            .await?;
        users
            .drain(..)
            .next()
            .ok_or_else(|| "Supabase no devolvió el perfil creado.".to_string())
    }

    async fn manejar_respuesta<T: for<'de> Deserialize<'de>>(
        &self,
        response: reqwest::Response,
        contexto: &str,
    ) -> Result<T, String> {
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.map_err(|error| {
                format!("Supabase {contexto} ({status}); no se pudo leer el error: {error}")
            })?;
            return Err(format!("Supabase {contexto} ({status}): {body}"));
        }
        response
            .json::<T>()
            .await
            .map_err(|error| format!("Error al parsear la respuesta de {contexto}: {error}"))
    }

    fn parse_url(&self, endpoint: &str) -> Result<Url, String> {
        Url::parse(endpoint).map_err(|error| format!("URL de Supabase inválida: {error}"))
    }

    pub async fn buscar_usuario_por_username(
        &self,
        username: &str,
    ) -> Result<Option<User>, String> {
        let mut url = self.parse_url(&self.endpoint("users"))?;
        url.query_pairs_mut()
            .append_pair("username", &format!("eq.{username}"))
            .append_pair("select", "id,username,created_at");
        let response = self
            .auth_request(self.http.get(url))
            .await?
            .send()
            .await
            .map_err(|error| format!("Error de red al buscar usuario: {error}"))?;
        let users: Vec<User> = self.manejar_respuesta(response, "SELECT users").await?;
        Ok(users.into_iter().next())
    }

    pub async fn crear_sesion(&self, playlist_id: &str, host_id: Uuid) -> Result<Uuid, String> {
        let response = self
            .auth_request(self.http.post(self.endpoint("shared_sessions")))
            .await?
            .header("Prefer", "return=representation")
            .json(&serde_json::json!({
                "playlist_id": playlist_id,
                "host_id": host_id
            }))
            .send()
            .await
            .map_err(|error| format!("Error de red al crear sesión: {error}"))?;
        let rows: Vec<SharedSession> = self.manejar_respuesta(response, "INSERT sessions").await?;
        rows.into_iter()
            .next()
            .map(|session| session.id)
            .ok_or_else(|| "Supabase no devolvió la sesión creada.".into())
    }

    pub async fn asignar_guest(&self, session_id: Uuid, guest_id: Uuid) -> Result<(), String> {
        let mut url = self.parse_url(&self.endpoint("shared_sessions"))?;
        url.query_pairs_mut()
            .append_pair("id", &format!("eq.{session_id}"));
        let response = self
            .auth_request(self.http.patch(url))
            .await?
            .header("Prefer", "return=representation")
            .json(&serde_json::json!({ "guest_id": guest_id, "status": "invited" }))
            .send()
            .await
            .map_err(|error| format!("Error de red al invitar: {error}"))?;
        self.require_updated_session(response, "INVITE").await
    }

    pub async fn listar_sesiones_usuario(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<SharedSession>, String> {
        let mut url = self.parse_url(&self.endpoint("shared_sessions"))?;
        url.query_pairs_mut()
            .append_pair(
                "or",
                &format!("(host_id.eq.{user_id},guest_id.eq.{user_id})"),
            )
            .append_pair("status", "eq.active")
            .append_pair(
                "select",
                "id,playlist_id,host_id,guest_id,status,created_at",
            )
            .append_pair("order", "created_at.desc");
        let response = self
            .auth_request(self.http.get(url))
            .await?
            .send()
            .await
            .map_err(|error| format!("Error de red al consultar sesiones: {error}"))?;
        self.manejar_respuesta(response, "SELECT sessions").await
    }

    pub async fn listar_invitaciones_pendientes(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<SharedSession>, String> {
        let mut url = self.parse_url(&self.endpoint("shared_sessions"))?;
        url.query_pairs_mut()
            .append_pair("guest_id", &format!("eq.{user_id}"))
            .append_pair("status", "eq.invited")
            .append_pair(
                "select",
                "id,playlist_id,host_id,guest_id,status,created_at",
            );
        let response = self
            .auth_request(self.http.get(url))
            .await?
            .send()
            .await
            .map_err(|error| format!("Error de red al consultar invitaciones: {error}"))?;
        self.manejar_respuesta(response, "SELECT invitations").await
    }

    pub async fn aceptar_invitacion(&self, session_id: Uuid) -> Result<(), String> {
        self.actualizar_invitacion(session_id, serde_json::json!({ "status": "active" }))
            .await
    }

    pub async fn rechazar_invitacion(&self, session_id: Uuid) -> Result<(), String> {
        // The supplied RLS policy requires guest_id to remain auth.uid() on update.
        self.actualizar_invitacion(session_id, serde_json::json!({ "status": "cancelled" }))
            .await
    }

    async fn actualizar_invitacion(
        &self,
        session_id: Uuid,
        body: serde_json::Value,
    ) -> Result<(), String> {
        let mut url = self.parse_url(&self.endpoint("shared_sessions"))?;
        url.query_pairs_mut()
            .append_pair("id", &format!("eq.{session_id}"))
            .append_pair("status", "eq.invited");
        let response = self
            .auth_request(self.http.patch(url))
            .await?
            .header("Prefer", "return=representation")
            .json(&body)
            .send()
            .await
            .map_err(|error| format!("Error de red al responder invitación: {error}"))?;
        self.require_updated_session(response, "INVITATION RESPONSE")
            .await
    }

    async fn require_updated_session(
        &self,
        response: reqwest::Response,
        contexto: &str,
    ) -> Result<(), String> {
        let rows: Vec<SharedSession> = self.manejar_respuesta(response, contexto).await?;
        if rows.is_empty() {
            return Err(format!(
                "No se encontró la sesión o no tienes permiso ({contexto})."
            ));
        }
        Ok(())
    }

    pub async fn eliminar_sesion(&self, session_id: Uuid, host_id: Uuid) -> Result<(), String> {
        let mut url = self.parse_url(&self.endpoint("shared_sessions"))?;
        url.query_pairs_mut()
            .append_pair("id", &format!("eq.{session_id}"))
            .append_pair("host_id", &format!("eq.{host_id}"));
        let response = self
            .auth_request(self.http.delete(url))
            .await?
            .header("Prefer", "return=representation")
            .send()
            .await
            .map_err(|error| format!("Error de red al eliminar sesión: {error}"))?;
        self.require_updated_session(response, "DELETE SESSION")
            .await
    }
}
