//! `POST /v1/webhooks/github`: deliveries from the platform GitHub App
//! (M1.5; TM-014). Public, because GitHub cannot sign in, so it proves
//! itself instead:
//! - the `X-Hub-Signature-256` HMAC over the raw body must match the
//!   webhook secret (`GITHUB_WEBHOOK_SECRET`, from Secrets Manager);
//! - each `X-GitHub-Delivery` id is recorded once; a replay is acknowledged
//!   and not processed again.
//!
//! Without a configured secret every delivery is refused (fail closed).
//! Deliveries are recorded now; the gate (Phase 3) acts on push and pull
//! request events.

use actix_web::{HttpRequest, HttpResponse, web};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    AppState,
    problem::{ApiError, Problem},
};

/// What happened to a delivery.
#[derive(Debug, Serialize, ToSchema)]
pub struct DeliveryResult {
    /// `recorded`, or `duplicate` for a delivery id seen before.
    pub status: &'static str,
}

fn header<'a>(req: &'a HttpRequest, name: &str) -> Option<&'a str> {
    req.headers().get(name).and_then(|v| v.to_str().ok())
}

fn plain(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Receive a GitHub webhook delivery.
#[utoipa::path(post, path = "/v1/webhooks/github", tag = "webhooks",
    request_body(content = String, description = "The event payload, as GitHub sent it"),
    params(
        ("X-Hub-Signature-256" = String, Header, description = "sha256=<hex HMAC of the body>"),
        ("X-GitHub-Delivery" = String, Header, description = "Delivery id (UUID)"),
        ("X-GitHub-Event" = String, Header, description = "Event name"),
    ),
    responses(
        (status = 200, description = "Recorded, or a replay acknowledged", body = DeliveryResult),
        (status = 400, description = "Missing or malformed delivery headers", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Bad signature", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "No webhook secret configured", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn github(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Bytes,
) -> Result<HttpResponse, ApiError> {
    let Some(secret) = state.github_webhook_secret.as_deref() else {
        return Err(ApiError::Unavailable);
    };
    let signature = header(&req, "x-hub-signature-256").unwrap_or_default();
    if !shipsure_github::webhook::verify(secret, &body, signature) {
        tracing::warn!("webhook with a bad signature refused");
        return Err(ApiError::Unauthorized);
    }
    let delivery = header(&req, "x-github-delivery")
        .and_then(|d| uuid::Uuid::parse_str(d).ok())
        .ok_or(ApiError::BadRequest)?;
    let event = header(&req, "x-github-event")
        .filter(|e| plain(e))
        .ok_or(ApiError::BadRequest)?;
    let action = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.get("action").and_then(|a| a.as_str()).map(str::to_owned))
        .filter(|a| plain(a));
    let first =
        shipsure_db::tenancy::record_github_delivery(&state.db, delivery, event, action.as_deref())
            .await
            .map_err(|error| {
                tracing::warn!(%error, "cannot record webhook delivery");
                ApiError::Unavailable
            })?;
    if !first {
        tracing::info!(%delivery, "webhook replay ignored");
        return Ok(HttpResponse::Ok().json(DeliveryResult {
            status: "duplicate",
        }));
    }
    tracing::info!(%delivery, %event, action = action.as_deref().unwrap_or(""), "webhook recorded");
    Ok(HttpResponse::Ok().json(DeliveryResult { status: "recorded" }))
}
