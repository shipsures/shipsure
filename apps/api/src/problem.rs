//! Errors as RFC 9457 problem details. Responses never include internals:
//! no stack traces, SQL, hostnames or configuration (docs/BRIEF.md §5).

use actix_web::{HttpResponse, ResponseError, http::StatusCode};
use serde::Serialize;
use utoipa::ToSchema;

/// RFC 9457 problem details body.
#[derive(Debug, Serialize, ToSchema)]
pub struct Problem {
    /// Problem type URI. `about:blank` means "see the status code".
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Short human-readable summary.
    pub title: &'static str,
    /// HTTP status code.
    pub status: u16,
}

/// Errors an API handler can return.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// The request is malformed, or a sign-in callback is unknown or expired.
    #[error("bad request")]
    BadRequest,
    /// The caller is not authenticated, or not allowed (deny by default).
    #[error("unauthorized")]
    Unauthorized,
    /// A cookie-authenticated change came from another origin (CSRF).
    #[error("forbidden")]
    Forbidden,
    /// No route matches.
    #[error("not found")]
    NotFound,
    /// A dependency (for example the database) is not available.
    #[error("service unavailable")]
    Unavailable,
    /// The identity provider failed or answered with something invalid.
    #[error("bad gateway")]
    BadGateway,
}

impl ApiError {
    const fn title(&self) -> &'static str {
        match self {
            Self::BadRequest => "Bad Request",
            Self::Unauthorized => "Unauthorized",
            Self::Forbidden => "Forbidden",
            Self::NotFound => "Not Found",
            Self::Unavailable => "Service Unavailable",
            Self::BadGateway => "Bad Gateway",
        }
    }
}

impl ResponseError for ApiError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::BadGateway => StatusCode::BAD_GATEWAY,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let status = self.status_code();
        HttpResponse::build(status)
            .content_type("application/problem+json")
            .json(Problem {
                kind: "about:blank",
                title: self.title(),
                status: status.as_u16(),
            })
    }
}
