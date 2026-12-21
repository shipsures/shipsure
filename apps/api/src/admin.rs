//! Platform admin endpoints (Phase 1 M1.2, decision 0037). Only a platform
//! admin with a second factor reaches them (`Permission::Admin`), and every
//! action is recorded in the platform audit log.

use actix_web::{HttpMessage, HttpRequest, HttpResponse, web};
use serde::{Deserialize, Serialize};
use shipsure_providers::{DirectoryError, Invited};
use utoipa::ToSchema;

use crate::{
    AppState,
    auth::Caller,
    problem::{ApiError, Problem},
    workspaces::plausible_email,
};

/// A tester to invite.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTester {
    /// The tester's email address. The directory emails them an invitation
    /// with a temporary password.
    pub email: String,
}

/// The result of inviting a tester.
#[derive(Debug, Serialize, ToSchema)]
pub struct TesterInvited {
    /// `invited` (an account was created and the email sent) or
    /// `already_exists` (nothing was sent).
    pub status: &'static str,
}

/// Invite a tester: create their account and send the invitation email.
/// Platform admins with a second factor only (TM-047).
#[utoipa::path(post, path = "/v1/admin/testers", tag = "admin",
    request_body = NewTester,
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Account created; invitation sent", body = TesterInvited),
        (status = 200, description = "An account with this address already exists", body = TesterInvited),
        (status = 400, description = "Invalid address", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not a platform admin with a second factor", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "The directory is unavailable", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn invite_tester(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<NewTester>,
) -> Result<HttpResponse, ApiError> {
    let caller = req
        .extensions()
        .get::<Caller>()
        .cloned()
        .ok_or(ApiError::Unauthorized)?;
    let email = body.email.trim();
    if !plausible_email(email) {
        return Err(ApiError::BadRequest);
    }
    let invited = state
        .directory
        .invite_tester(email)
        .await
        .map_err(|error| match error {
            DirectoryError::InvalidAddress => ApiError::BadRequest,
            DirectoryError::Unavailable(_) => {
                tracing::warn!(%error, "tester invitation failed");
                ApiError::Unavailable
            }
        })?;
    let (action, subject, status, mut response) = match &invited {
        Invited::Created { subject } => (
            "tester.invited",
            subject,
            "invited",
            HttpResponse::Created(),
        ),
        Invited::AlreadyExists { subject } => (
            "tester.already_exists",
            subject,
            "already_exists",
            HttpResponse::Ok(),
        ),
    };
    // The account exists now; if the audit write fails the admin sees an
    // error and retries, which finds the account and records the retry.
    shipsure_db::tenancy::record_platform_audit(
        &state.db,
        &caller.subject,
        action,
        subject,
        &serde_json::json!({}),
    )
    .await
    .map_err(|error| {
        tracing::warn!(%error, "cannot record admin action");
        ApiError::Unavailable
    })?;
    tracing::info!(admin = %caller.subject, %action, "admin action");
    Ok(response.json(TesterInvited { status }))
}
