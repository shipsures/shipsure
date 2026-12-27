//! Request logging for the Actix services.
//!
//! One span per request, as `tracing-actix-web`'s default builder makes it,
//! and one event for a failed request at a level that matches what it means.
//! The default warned on every client error, so expected answers (a
//! preview that is still starting, a missing page) buried the ones worth a
//! look (2026-12-27 log review):
//! - a server error (5xx) is an error;
//! - a refused sign-in, permission or rate limit (401, 403, 429) is a
//!   warning, since a run of them can be an attack;
//! - any other client error (a 404, a 409 "not ready", an invalid body) is
//!   information.

use actix_web::Error;
use actix_web::body::MessageBody;
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::StatusCode;
use tracing::Span;
use tracing_actix_web::{DefaultRootSpanBuilder, RootSpanBuilder};

/// Use with `TracingLogger::<RequestLog>::new()`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RequestLog;

/// The level a failed request is logged at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// An expected answer.
    Info,
    /// Refused access: worth a look when it repeats.
    Warn,
    /// The service failed.
    Error,
}

/// The level for a failed request's status.
#[must_use]
pub fn level(status: StatusCode) -> Level {
    if status.is_server_error() {
        Level::Error
    } else if matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
    ) {
        Level::Warn
    } else {
        Level::Info
    }
}

impl RootSpanBuilder for RequestLog {
    fn on_request_start(request: &ServiceRequest) -> Span {
        DefaultRootSpanBuilder::on_request_start(request)
    }

    fn on_request_end<B: MessageBody>(span: Span, outcome: &Result<ServiceResponse<B>, Error>) {
        let failure = match outcome {
            Ok(response) => response
                .response()
                .error()
                .map(|e| (response.status(), format!("{:?}", e.as_response_error()))),
            Err(error) => {
                let e = error.as_response_error();
                Some((e.status_code(), format!("{e:?}")))
            }
        };
        DefaultRootSpanBuilder::on_request_end(span.clone(), outcome);
        if let Some((status, detail)) = failure {
            span.in_scope(|| match level(status) {
                Level::Error => tracing::error!("request failed: {detail}"),
                Level::Warn => tracing::warn!("request refused: {detail}"),
                Level::Info => tracing::info!("request refused: {detail}"),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_match_what_a_status_means() {
        assert_eq!(level(StatusCode::INTERNAL_SERVER_ERROR), Level::Error);
        assert_eq!(level(StatusCode::SERVICE_UNAVAILABLE), Level::Error);
        assert_eq!(level(StatusCode::UNAUTHORIZED), Level::Warn);
        assert_eq!(level(StatusCode::FORBIDDEN), Level::Warn);
        assert_eq!(level(StatusCode::TOO_MANY_REQUESTS), Level::Warn);
        assert_eq!(level(StatusCode::CONFLICT), Level::Info);
        assert_eq!(level(StatusCode::NOT_FOUND), Level::Info);
        assert_eq!(level(StatusCode::BAD_REQUEST), Level::Info);
    }
}
