//! Shipsure control-plane API. Handlers stay thin: parse, authorise, call the
//! domain, map the result (docs/BRIEF.md §4).
#![forbid(unsafe_code)]

pub mod auth;
pub mod health;
pub mod me;
pub mod openapi;
pub mod problem;
pub mod routes;

use std::sync::Arc;

use actix_web::{
    App, Error, HttpMessage,
    body::MessageBody,
    dev::{ServiceFactory, ServiceRequest, ServiceResponse},
    http::header,
    middleware::{DefaultHeaders, Next, from_fn},
    web,
};
use shipsure_db::PgPool;

/// Shared state for handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Database pool (connects lazily).
    pub db: PgPool,
    /// Access-token validator for the platform's user pool.
    pub auth: Arc<auth::TokenValidator>,
}

/// Longest accepted `Authorization` header value.
const MAX_TOKEN_BYTES: usize = 8 * 1024;

/// Mark the request authenticated when it carries a valid access token. A
/// missing or invalid token leaves it anonymous; the route's permission
/// gate then decides (deny by default).
async fn authenticate(
    req: ServiceRequest,
    next: Next<impl MessageBody>,
) -> Result<ServiceResponse<impl MessageBody>, Error> {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .filter(|v| v.len() <= MAX_TOKEN_BYTES)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned);
    if let (Some(token), Some(state)) = (token, req.app_data::<web::Data<AppState>>().cloned()) {
        match state.auth.validate(&token).await {
            Ok(caller) => {
                req.extensions_mut().insert(routes::Authenticated);
                req.extensions_mut().insert(caller);
            }
            Err(error) => tracing::debug!(%error, "access token rejected"),
        }
    }
    next.call(req).await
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
        .wrap(from_fn(authenticate))
        .wrap(tracing_actix_web::TracingLogger::default())
        .configure(routes::configure)
        .default_service(web::to(|| async {
            Err::<actix_web::HttpResponse, _>(problem::ApiError::NotFound)
        }))
}
