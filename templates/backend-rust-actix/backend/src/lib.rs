//! The app's backend. `app` builds the HTTP application from its state;
//! `main.rs` reads the configuration and runs it.
#![forbid(unsafe_code)]

pub mod error;
pub mod features;
pub mod modules;
pub mod platform;
pub mod request_log;

use std::{sync::Arc, time::Duration};

use actix_web::{
    App, Error, HttpResponse,
    body::MessageBody,
    dev::{ServiceFactory, ServiceRequest, ServiceResponse},
    http::{Method, header},
    middleware::{DefaultHeaders, Next, from_fn},
    web,
};
use sqlx::PgPool;

use crate::{error::AppError, modules::auth};

/// Settings from the environment (docs/plan/07: all configuration from
/// environment variables).
#[derive(Debug, Clone)]
pub struct Config {
    /// The address people open the app at, for example
    /// `https://bookings.example.se` (`APP_ORIGIN`). Links in emails start
    /// with it, and changes from any other origin are refused.
    pub app_origin: String,
}

/// Shared state for handlers.
#[derive(Clone)]
pub struct AppState {
    /// Database pool.
    pub db: PgPool,
    /// The platform SDK.
    pub platform: platform::Platform,
    /// Settings.
    pub config: Config,
    /// Sign-in, sign-up and reset attempts.
    pub attempts: Arc<auth::limits::Attempts>,
    /// A hash checked when an address has no account (equal timing).
    pub decoy_hash: Arc<String>,
}

impl AppState {
    /// State with a fresh attempt counter and decoy hash.
    ///
    /// # Errors
    /// If the decoy hash cannot be made.
    pub fn new(db: PgPool, platform: platform::Platform, config: Config) -> Result<Self, AppError> {
        Ok(Self {
            db,
            platform,
            config,
            attempts: Arc::default(),
            decoy_hash: Arc::new(auth::secrets::decoy_hash()?),
        })
    }
}

/// Largest accepted request body.
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// `GET /healthz`: 200 only when the database answers (docs/plan/07).
async fn healthz(state: web::Data<AppState>) -> HttpResponse {
    let ok = tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query("SELECT 1").execute(&state.db),
    )
    .await
    .is_ok_and(|r| r.is_ok());
    if ok {
        HttpResponse::Ok().json(serde_json::json!({ "status": "ok" }))
    } else {
        HttpResponse::ServiceUnavailable().json(serde_json::json!({ "status": "unavailable" }))
    }
}

/// Refuse a change (any method but GET, HEAD and OPTIONS) whose `Origin` is
/// not the app's own: browsers send it on every such request, so another
/// site cannot act with the user's cookie (CSRF).
async fn same_origin(
    req: ServiceRequest,
    next: Next<impl MessageBody + 'static>,
) -> Result<ServiceResponse<impl MessageBody>, Error> {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let allowed = safe
        || req.app_data::<web::Data<AppState>>().is_some_and(|state| {
            req.headers()
                .get(header::ORIGIN)
                .and_then(|o| o.to_str().ok())
                .is_some_and(|o| o == state.config.app_origin)
        });
    if allowed {
        Ok(next.call(req).await?.map_into_left_body())
    } else {
        Ok(req
            .into_response(actix_web::ResponseError::error_response(
                &AppError::Forbidden,
            ))
            .map_into_right_body())
    }
}

/// The HTTP application: health, the auth module, features, limits,
/// security headers and request logging with a request id.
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
        .app_data(
            web::JsonConfig::default()
                .limit(MAX_BODY_BYTES)
                .error_handler(|_, _| AppError::BadRequest.into()),
        )
        .wrap(from_fn(same_origin))
        .wrap(
            DefaultHeaders::new()
                .add((header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
                .add((header::CACHE_CONTROL, "no-store"))
                .add((header::REFERRER_POLICY, "same-origin")),
        )
        .wrap(tracing_actix_web::TracingLogger::<request_log::RequestLog>::new())
        .route("/healthz", web::get().to(healthz))
        .configure(auth::configure)
        .configure(features::configure)
        .default_service(web::to(|| async {
            Err::<HttpResponse, _>(AppError::NotFound)
        }))
}
