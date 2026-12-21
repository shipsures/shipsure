//! Errors as JSON problem details (RFC 9457). Responses never include
//! internals: no SQL, stack traces or configuration.

use actix_web::{HttpResponse, ResponseError, http::StatusCode};
use serde::Serialize;

#[derive(Serialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: &'static str,
    title: &'static str,
    status: u16,
}

/// Errors a handler can return.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The input is invalid.
    #[error("bad request")]
    BadRequest,
    /// Not signed in, or the credentials are wrong.
    #[error("unauthorized")]
    Unauthorized,
    /// Signed in but not allowed, or a change from another site.
    #[error("forbidden")]
    Forbidden,
    /// No such item.
    #[error("not found")]
    NotFound,
    /// Too many attempts.
    #[error("too many requests")]
    TooManyRequests,
    /// A dependency failed. The cause is logged, not shown.
    #[error("internal error")]
    Internal,
}

impl AppError {
    /// Log `error` and return [`AppError::Internal`].
    pub fn internal(error: impl std::fmt::Display) -> Self {
        tracing::error!(%error, "internal error");
        Self::Internal
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

impl ResponseError for AppError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let status = self.status_code();
        let title = match self {
            Self::BadRequest => "Bad Request",
            Self::Unauthorized => "Unauthorized",
            Self::Forbidden => "Forbidden",
            Self::NotFound => "Not Found",
            Self::TooManyRequests => "Too Many Requests",
            Self::Internal => "Internal Server Error",
        };
        HttpResponse::build(status)
            .content_type("application/problem+json")
            .json(Problem {
                kind: "about:blank",
                title,
                status: status.as_u16(),
            })
    }
}
