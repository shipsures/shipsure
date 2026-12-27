//! Request logging: one span per request, and one event for a failed
//! request at a level that matches what it means. The library's default
//! warned on every client error, so normal answers (a visitor who is not
//! signed in, a missing page) filled the log with warnings.
//! - a server error (5xx) is an error;
//! - a refused permission or rate limit (403, 429) is a warning;
//! - any other client error (401, 404, an invalid body) is information.

use actix_web::Error;
use actix_web::body::MessageBody;
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::StatusCode;
use tracing::Span;
use tracing_actix_web::{DefaultRootSpanBuilder, RootSpanBuilder};

/// Use with `TracingLogger::<RequestLog>::new()`.
pub struct RequestLog;

/// The level a failed request is logged at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// An expected answer.
    Info,
    /// Refused: worth a look when it repeats.
    Warn,
    /// The app failed.
    Error,
}

/// The level for a failed request's status.
pub fn level(status: StatusCode) -> Level {
    if status.is_server_error() {
        Level::Error
    } else if matches!(
        status,
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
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
        assert_eq!(level(StatusCode::FORBIDDEN), Level::Warn);
        assert_eq!(level(StatusCode::TOO_MANY_REQUESTS), Level::Warn);
        assert_eq!(level(StatusCode::UNAUTHORIZED), Level::Info);
        assert_eq!(level(StatusCode::NOT_FOUND), Level::Info);
    }
}
