//! `/v1/me`: who the caller is. The thin slice's authenticated call.

use actix_web::{HttpMessage, HttpRequest, HttpResponse};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{auth::Caller, problem::ApiError};

/// The authenticated caller.
#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    /// Stable user id.
    pub subject: String,
}

/// Return the authenticated caller.
#[utoipa::path(get, path = "/v1/me", tag = "identity",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The caller", body = Me),
        (status = 401, description = "Missing or invalid access token", body = crate::problem::Problem,
            content_type = "application/problem+json"),
    ))]
pub async fn me(req: HttpRequest) -> Result<HttpResponse, ApiError> {
    let caller = req
        .extensions()
        .get::<Caller>()
        .cloned()
        .ok_or(ApiError::Unauthorized)?;
    Ok(HttpResponse::Ok().json(Me {
        subject: caller.subject,
    }))
}
