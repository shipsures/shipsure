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
    /// The caller is not authenticated (deny by default).
    #[error("unauthorized")]
    Unauthorized,
    /// The caller is authenticated but not allowed: not a member of the
    /// workspace, a role too low, or a cookie-authenticated change from
    /// another origin (CSRF).
    #[error("forbidden")]
    Forbidden,
    /// No route matches, or the named item does not exist.
    #[error("not found")]
    NotFound,
    /// The request conflicts with the current state (for example removing
    /// the last owner, or a limit reached).
    #[error("conflict")]
    Conflict,
    /// The caller already has as many active sandboxes as allowed
    /// (TM-052). Type `urn:shipsure:problem:sandbox-limit`.
    #[error("sandbox limit")]
    SandboxLimit,
    /// The item is not ready for this yet: a project whose repository is
    /// still being set up, or a session whose sandbox is not running. Type
    /// `urn:shipsure:problem:not-ready`.
    #[error("not ready")]
    NotReady,
    /// A message is longer than the limit. Type
    /// `urn:shipsure:problem:message-too-long`.
    #[error("message too long")]
    MessageTooLong,
    /// A message holds key-like text and was not stored (TM-006). Type
    /// `urn:shipsure:problem:secret-in-message`.
    #[error("secret in message")]
    SecretInMessage,
    /// The route's rate limit for this caller is used up.
    #[error("too many requests")]
    TooManyRequests,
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
            Self::Conflict => "Conflict",
            Self::SandboxLimit => "Sandbox limit reached",
            Self::NotReady => "Not ready yet",
            Self::MessageTooLong => "Message too long",
            Self::SecretInMessage => "The message looks like it holds a key or password",
            Self::TooManyRequests => "Too Many Requests",
            Self::Unavailable => "Service Unavailable",
            Self::BadGateway => "Bad Gateway",
        }
    }
}

impl ResponseError for ApiError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest | Self::MessageTooLong => StatusCode::BAD_REQUEST,
            Self::SecretInMessage => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict | Self::SandboxLimit | Self::NotReady => StatusCode::CONFLICT,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::BadGateway => StatusCode::BAD_GATEWAY,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let status = self.status_code();
        HttpResponse::build(status)
            .content_type("application/problem+json")
            .json(Problem {
                kind: match self {
                    Self::SandboxLimit => "urn:shipsure:problem:sandbox-limit",
                    Self::NotReady => "urn:shipsure:problem:not-ready",
                    Self::MessageTooLong => "urn:shipsure:problem:message-too-long",
                    Self::SecretInMessage => "urn:shipsure:problem:secret-in-message",
                    _ => "about:blank",
                },
                title: self.title(),
                status: status.as_u16(),
            })
    }
}
