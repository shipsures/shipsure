//! GitHub tokens for sandboxes (decision 0045 §3; TM-015, TM-048). A
//! sandbox asks the model proxy, which forwards the request with the
//! sandbox's credential to `POST /internal/git-token` on the worker's
//! internal port. Only the model proxy's security group reaches that port.
//! The worker checks the credential itself, checks that the session still
//! runs, and mints a token for that session's repository only, contents
//! only, valid under an hour. The App's key never leaves the worker.

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use actix_web::{HttpRequest, HttpResponse, http::header, web};
use shipsure_db::{PgPool, model as db};
use shipsure_domain::{
    ids::{BuilderSessionId, WorkspaceId},
    model::ModelKeys,
};
use shipsure_github::{GitHub, TokenScope};

/// How long the sandbox should use a token before asking again. GitHub's
/// tokens last an hour; this leaves a margin.
pub const USE_FOR_SECS: u64 = 50 * 60;

/// Mints sandbox tokens.
#[derive(Clone)]
pub struct GitTokens {
    keys: Arc<ModelKeys>,
    github: Option<Arc<GitHub>>,
    pool: PgPool,
}

impl std::fmt::Debug for GitTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitTokens")
            .field("github", &self.github.is_some())
            .finish_non_exhaustive()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn refused() -> HttpResponse {
    HttpResponse::Unauthorized().finish()
}

impl GitTokens {
    /// `github` is `None` until the owner has stored the App's key.
    #[must_use]
    pub fn new(keys: Arc<ModelKeys>, github: Option<Arc<GitHub>>, pool: PgPool) -> Self {
        Self { keys, github, pool }
    }

    /// Answer one request.
    pub async fn answer(&self, req: &HttpRequest) -> HttpResponse {
        let Some(token) = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return refused();
        };
        let Ok(grant) = self.keys.verify(token, now()) else {
            return refused();
        };
        let (Ok(session), Ok(workspace)) = (
            BuilderSessionId::parse(&grant.session),
            WorkspaceId::parse(&grant.workspace),
        ) else {
            return refused();
        };
        let found = match db::session(&self.pool, &workspace, &session).await {
            Ok(found) => found,
            Err(error) => {
                tracing::error!(%error, "session check failed");
                return HttpResponse::ServiceUnavailable().finish();
            }
        };
        let Some(s) = found.filter(db::ModelSession::active) else {
            return refused();
        };
        let Some(github) = &self.github else {
            return HttpResponse::ServiceUnavailable().finish();
        };
        let Some(name) = s
            .repository
            .as_deref()
            .and_then(|r| r.strip_prefix(&format!("{}/", github.org())))
        else {
            return refused();
        };
        match github.token(&TokenScope::sandbox(name)).await {
            Ok(t) => {
                tracing::info!(session_id = %session, "sandbox git token issued");
                HttpResponse::Ok()
                    .insert_header((header::CACHE_CONTROL, "no-store"))
                    .json(serde_json::json!({
                        "token": t.expose(),
                        "use_for_seconds": USE_FOR_SECS,
                    }))
            }
            Err(error) => {
                tracing::error!(session_id = %session, %error, "sandbox git token failed");
                HttpResponse::ServiceUnavailable().finish()
            }
        }
    }
}

/// `POST /internal/git-token`.
pub async fn route(tokens: web::Data<GitTokens>, req: HttpRequest) -> HttpResponse {
    tokens.answer(&req).await
}
