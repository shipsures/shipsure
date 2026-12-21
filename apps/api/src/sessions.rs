//! Builder sessions and previews (M1.6, decision 0041). Editors and owners
//! start a session on a project whose repository is ready; the worker
//! starts its sandbox. One active sandbox per tester (TM-052). A preview
//! link is a five-minute token for the caller and that session only
//! (TM-049), opened on the preview proxy's own hostname (TM-011).
//!
//! Starting needs no idempotency key: a retried start meets the cap and
//! gets 409, so it never starts a second sandbox (as decision 0036).

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use actix_web::{HttpMessage, HttpRequest, HttpResponse, web};
use serde::Serialize;
use shipsure_db::{
    builder::{self, SessionView, StartOutcome},
    tenancy::Scope,
};
use shipsure_domain::{
    ids::{BuilderSessionId, ProjectId},
    preview::{Kind, PreviewKeys},
};
use utoipa::ToSchema;

use crate::{
    AppState,
    problem::{ApiError, Problem},
    routes::WorkspaceAccess,
};

/// Where previews are served and how links are signed.
pub struct PreviewConfig {
    /// `https://<preview host>`, no trailing slash.
    pub origin: String,
    /// Signs entry tokens.
    pub keys: PreviewKeys,
}

impl std::fmt::Debug for PreviewConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewConfig")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl PreviewConfig {
    /// From the preview origin and the shared key; `None` if either is
    /// missing or unusable (previews are then unavailable).
    #[must_use]
    pub fn new(origin: &str, key: &[u8]) -> Option<Arc<Self>> {
        let origin = origin.trim_end_matches('/');
        if !origin.starts_with("https://") || origin.len() <= "https://".len() {
            return None;
        }
        Some(Arc::new(Self {
            origin: origin.to_owned(),
            keys: PreviewKeys::new(key).ok()?,
        }))
    }
}

/// A builder session.
#[derive(Debug, Serialize, ToSchema)]
pub struct Session {
    /// Session id (`ses_…`).
    pub id: String,
    /// Project id.
    pub project_id: String,
    /// `starting`, `running`, `paused`, `stopped` or `failed`.
    pub state: String,
    /// Why it stopped, if it did: for example `idle` or `stopped-by-user`.
    pub stop_reason: Option<String>,
    /// When it started (RFC 3339, UTC).
    pub created_at: String,
}

impl From<SessionView> for Session {
    fn from(s: SessionView) -> Self {
        Self {
            id: s.id.to_string(),
            project_id: s.project.to_string(),
            state: s.state,
            stop_reason: s.stop_reason,
            created_at: s.created_at,
        }
    }
}

/// A preview link.
#[derive(Debug, Serialize, ToSchema)]
pub struct PreviewLink {
    /// Open this within five minutes; it works for the caller only.
    pub url: String,
}

fn access(req: &HttpRequest) -> Result<WorkspaceAccess, ApiError> {
    req.extensions()
        .get::<WorkspaceAccess>()
        .cloned()
        .ok_or(ApiError::Forbidden)
}

fn unavailable(error: shipsure_db::DbError) -> ApiError {
    tracing::warn!(%error, "session query failed");
    ApiError::Unavailable
}

/// Start a builder session on a project (editors and owners). Its sandbox
/// starts in the background; poll the session until it is `running`.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/projects/{project_id}/sessions", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("project_id" = String, Path, description = "Project id")),
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Started", body = Session),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such project in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The project's repository is not ready (`urn:shipsure:problem:not-ready`), or the caller already has an active sandbox (`urn:shipsure:problem:sandbox-limit`)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn start(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let project = ProjectId::parse(&path.1).map_err(|_| ApiError::NotFound)?;
    match builder::start_session(
        &state.db,
        &access.user,
        &access.workspace,
        &project,
        state.sandbox_limit,
    )
    .await
    .map_err(unavailable)?
    {
        StartOutcome::Started(s) => {
            tracing::info!(session_id = %s.id, project_id = %project, "session started");
            Ok(HttpResponse::Created().json(Session::from(s)))
        }
        StartOutcome::NoProject => Err(ApiError::NotFound),
        StartOutcome::RepositoryNotReady => Err(ApiError::NotReady),
        StartOutcome::Limit => Err(ApiError::SandboxLimit),
    }
}

fn session_id(path: &web::Path<(String, String)>) -> Result<BuilderSessionId, ApiError> {
    BuilderSessionId::parse(&path.1).map_err(|_| ApiError::NotFound)
}

/// A session's state (editors and owners). Reading it counts as activity:
/// a sandbox stops after 15 minutes without.
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id")),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The session", body = Session),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn get(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path)?;
    let scope = Scope::member(&access.user, &access.workspace);
    let session = builder::touch_session(&state.db, &scope, &id)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::NotFound)?;
    Ok(HttpResponse::Ok().json(Session::from(session)))
}

/// A preview link for a running session, for the caller only (editors and
/// owners). It must be opened within five minutes.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/preview", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id")),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "A preview link", body = PreviewLink),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The sandbox is not running (`urn:shipsure:problem:not-ready`)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Previews are not configured here", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn preview(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path)?;
    let scope = Scope::member(&access.user, &access.workspace);
    let session = builder::touch_session(&state.db, &scope, &id)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::NotFound)?;
    if session.state != "running" {
        return Err(ApiError::NotReady);
    }
    let config = state.preview.as_ref().ok_or(ApiError::Unavailable)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let token = config
        .keys
        .issue(Kind::Enter, id.as_str(), access.user.as_str(), now)
        .map_err(|_| ApiError::Unavailable)?;
    tracing::info!(session_id = %id, user_id = %access.user, "preview link issued");
    Ok(HttpResponse::Ok()
        .insert_header(("cache-control", "no-store"))
        .json(PreviewLink {
            url: format!("{}/_shipsure/enter?token={token}", config.origin),
        }))
}

/// Stop a session's sandbox (editors and owners). Stopping a stopped
/// session succeeds.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/stop", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id")),
    security(("bearer" = [])),
    responses(
        (status = 202, description = "Stopping"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn stop(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path)?;
    if builder::request_stop(&state.db, &access.user, &access.workspace, &id)
        .await
        .map_err(unavailable)?
    {
        Ok(HttpResponse::Accepted().finish())
    } else {
        Err(ApiError::NotFound)
    }
}
