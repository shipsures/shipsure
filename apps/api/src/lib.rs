//! Shipsure control-plane API. Handlers stay thin: parse, authorise, call the
//! domain, map the result (docs/BRIEF.md §4).
#![forbid(unsafe_code)]

pub mod health;
pub mod openapi;
pub mod problem;
pub mod routes;

use actix_web::{
    App, Error,
    body::MessageBody,
    dev::{ServiceFactory, ServiceRequest, ServiceResponse},
    http::header,
    middleware::DefaultHeaders,
    web,
};
use shipsure_db::PgPool;

/// Shared state for handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Database pool (connects lazily).
    pub db: PgPool,
}

/// Largest accepted request body (docs/BRIEF.md §5: input size limits).
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// Build the application with its routes, limits and security headers.
pub fn app(
    state: AppState,
) -> App<
    impl ServiceFactory<
        ServiceRequest,
        Config = (),
        Response = ServiceResponse<impl MessageBody>,
        Error = Error,
        InitError = (),
    >,
> {
    App::new()
        .app_data(web::Data::new(state))
        .app_data(web::PayloadConfig::new(MAX_BODY_BYTES))
        .app_data(web::JsonConfig::default().limit(MAX_BODY_BYTES))
        .wrap(
            DefaultHeaders::new()
                .add((header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
                .add((header::CACHE_CONTROL, "no-store"))
                .add((header::REFERRER_POLICY, "no-referrer"))
                .add((
                    header::CONTENT_SECURITY_POLICY,
                    "default-src 'none'; frame-ancestors 'none'",
                ))
                .add((
                    header::STRICT_TRANSPORT_SECURITY,
                    "max-age=31536000; includeSubDomains",
                )),
        )
        .wrap(tracing_actix_web::TracingLogger::default())
        .configure(routes::configure)
        .default_service(web::to(|| async {
            Err::<actix_web::HttpResponse, _>(problem::ApiError::NotFound)
        }))
}
