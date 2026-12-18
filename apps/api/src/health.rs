//! Liveness and readiness (docs/BRIEF.md §4: `/healthz` and `/readyz` on
//! every service). `/readyz` succeeds only when the database answers.

use std::time::Duration;

use actix_web::{HttpResponse, web};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{AppState, problem::ApiError};

/// Health or readiness status.
#[derive(Debug, Serialize, ToSchema)]
pub struct Status {
    /// `ok` or `ready`.
    pub status: &'static str,
}

const DB_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// The process is running.
#[utoipa::path(get, path = "/healthz", tag = "health",
    responses((status = 200, description = "The process is running", body = Status)))]
pub async fn healthz() -> HttpResponse {
    HttpResponse::Ok().json(Status { status: "ok" })
}

/// The service can reach its database.
#[utoipa::path(get, path = "/readyz", tag = "health",
    responses(
        (status = 200, description = "The database answers", body = Status),
        (status = 503, description = "The database does not answer", body = crate::problem::Problem,
            content_type = "application/problem+json"),
    ))]
pub async fn readyz(state: web::Data<AppState>) -> Result<HttpResponse, ApiError> {
    shipsure_db::ping(&state.db, DB_CHECK_TIMEOUT)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "readiness check failed");
            ApiError::Unavailable
        })?;
    Ok(HttpResponse::Ok().json(Status { status: "ready" }))
}
