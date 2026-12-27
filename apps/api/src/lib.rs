//! Shipsure control-plane API. Handlers stay thin: parse, authorise, call the
//! domain, map the result (docs/BRIEF.md §4).
#![forbid(unsafe_code)]

pub mod admin;
pub mod auth;
pub mod chat;
pub mod health;
pub mod me;
pub mod oidc;
pub mod openapi;
pub mod problem;
pub mod projects;
pub mod ratelimit;
pub mod routes;
pub mod sessions;
pub mod signin;
pub mod webhooks;
pub mod workspaces;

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
use shipsure_domain::session;

/// Shared state for handlers.
#[derive(Clone)]
pub struct AppState {
    /// Database pool (connects lazily).
    pub db: PgPool,
    /// Access- and ID-token validator for the platform's user pool.
    pub auth: Arc<auth::TokenValidator>,
    /// The user pool's sign-in endpoints and this environment's origin.
    pub oidc: Arc<oidc::OidcClient>,
    /// Per-route request counts, shared by every worker (TM-013).
    pub limiter: Arc<ratelimit::Limiter>,
    /// The user directory: admin status and tester accounts.
    pub directory: Arc<dyn shipsure_providers::Directory>,
    /// The GitHub App's webhook secret; `None` refuses every delivery.
    pub github_webhook_secret: Option<Arc<Vec<u8>>>,
    /// The preview origin and signing key; `None` makes previews unavailable.
    pub preview: Option<Arc<sessions::PreviewConfig>>,
    /// Most active sandboxes per tester (decision 0041: one).
    pub sandbox_limit: i64,
    /// Open event streams per person (TM-052).
    pub streams: Arc<chat::StreamLimiter>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("auth", &self.auth)
            .finish_non_exhaustive()
    }
}

/// Longest accepted `Authorization` header value.
const MAX_TOKEN_BYTES: usize = 8 * 1024;

/// Who the request comes from, if anyone: a valid bearer access token
/// (non-browser clients) or a live session cookie (browsers). A
/// cookie-authenticated request with an unsafe method must come from the
/// platform's own origin, or it stays anonymous (CSRF protection).
async fn identify(req: &ServiceRequest, state: &AppState) -> Option<auth::Caller> {
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .filter(|v| v.len() <= MAX_TOKEN_BYTES)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if let Some(token) = bearer {
        return match state.auth.validate(token).await {
            Ok(caller) => Some(caller),
            Err(error) => {
                tracing::debug!(%error, "access token rejected");
                None
            }
        };
    }
    let session_id = signin::session_id(req.headers())?;
    if session::is_unsafe_method(req.method().as_str())
        && !signin::same_origin(req.request(), &state.oidc.config().public_origin)
    {
        tracing::debug!("cookie request from another origin ignored");
        return None;
    }
    match shipsure_db::sessions::touch_session(
        &state.db,
        &signin::hash(&session_id),
        session::IDLE_TIMEOUT_SECS,
    )
    .await
    {
        Ok(subject) => subject.map(|subject| auth::Caller { subject }),
        Err(error) => {
            tracing::warn!(%error, "session lookup failed");
            None
        }
    }
}

/// Mark the request authenticated when [`identify`] finds a caller. Anyone
/// else stays anonymous; the route's permission gate then decides (deny by
/// default).
/// Record `http.server.request.duration` for every request, labelled with
/// the matched route template, never the raw path (decision 0031).
async fn request_metrics(
    req: ServiceRequest,
    next: Next<impl MessageBody>,
) -> Result<ServiceResponse<impl MessageBody>, Error> {
    let started = std::time::Instant::now();
    let method = req.method().as_str().to_owned();
    let metrics = req
        .app_data::<web::Data<shipsure_telemetry::metrics::HttpServerMetrics>>()
        .cloned();
    let result = next.call(req).await;
    if let Some(metrics) = metrics {
        let (route, status) = match &result {
            Ok(res) => (res.request().match_pattern(), res.status().as_u16()),
            Err(error) => (None, error.as_response_error().status_code().as_u16()),
        };
        metrics.record(
            &method,
            route.as_deref().unwrap_or("unmatched"),
            status,
            started.elapsed(),
        );
    }
    result
}

async fn authenticate(
    req: ServiceRequest,
    next: Next<impl MessageBody>,
) -> Result<ServiceResponse<impl MessageBody>, Error> {
    if let Some(state) = req.app_data::<web::Data<AppState>>().cloned()
        && let Some(caller) = identify(&req, &state).await
    {
        req.extensions_mut().insert(caller);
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
        .app_data(web::Data::new(
            shipsure_telemetry::metrics::HttpServerMetrics::new(
                &shipsure_telemetry::metrics::meter(),
            ),
        ))
        .app_data(web::PayloadConfig::new(MAX_BODY_BYTES))
        .app_data(
            web::JsonConfig::default()
                .limit(MAX_BODY_BYTES)
                .error_handler(|_, _| problem::ApiError::BadRequest.into()),
        )
        .app_data(
            web::QueryConfig::default().error_handler(|_, _| problem::ApiError::BadRequest.into()),
        )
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
        .wrap(from_fn(request_metrics))
        .wrap(tracing_actix_web::TracingLogger::<
            shipsure_telemetry::requests::RequestLog,
        >::new())
        .configure(routes::configure)
        .default_service(web::to(|| async {
            Err::<actix_web::HttpResponse, _>(problem::ApiError::NotFound)
        }))
}
