//! Binary entry point: configuration from the environment, logging, the
//! database pool and the HTTP server with timeouts and graceful shutdown.
#![forbid(unsafe_code)]

use std::{env, time::Duration};

use actix_web::HttpServer;
use std::sync::Arc;

use shipsure_api::{
    AppState, app,
    auth::TokenValidator,
    oidc::{OidcClient, OidcConfig},
};
use shipsure_db::{PoolConfig, lazy_pool};

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("missing environment variable {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Telemetry(#[from] shipsure_telemetry::TelemetryError),
    #[error(transparent)]
    Db(#[from] shipsure_db::DbError),
    #[error("server error")]
    Io(#[from] std::io::Error),
    #[error("unhealthy: {0}")]
    Probe(#[from] shipsure_telemetry::probe::ProbeError),
    #[error("cannot build the token validator")]
    Auth(#[from] reqwest::Error),
}

fn var(name: &'static str) -> Result<String, StartupError> {
    env::var(name).map_err(|_| StartupError::Missing(name))
}

fn var_or<T: std::str::FromStr>(name: &'static str, default: T) -> Result<T, StartupError> {
    match env::var(name) {
        Ok(v) => v.parse().map_err(|_| StartupError::Invalid(name)),
        Err(_) => Ok(default),
    }
}

/// The GitHub App's webhook secret, read from Secrets Manager with the API's
/// task role (`GITHUB_WEBHOOK_SECRET_ID`); never logged. Until the owner
/// stores one (at least 32 characters), every delivery is refused.
async fn webhook_secret() -> Option<Arc<Vec<u8>>> {
    let id = env::var("GITHUB_WEBHOOK_SECRET_ID")
        .ok()
        .filter(|s| !s.is_empty())?;
    match shipsure_providers_aws::secrets::read_secret(&id).await {
        Ok(secret) if secret.len() >= 32 => Some(Arc::new(secret.into_bytes())),
        Ok(_) => {
            tracing::warn!("GitHub webhook secret too short; deliveries refused");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "GitHub webhook secret not available; deliveries refused");
            None
        }
    }
}

#[actix_web::main]
async fn main() -> Result<(), StartupError> {
    // `shipsure-api healthcheck`: the container health check (no shell in the image).
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        use shipsure_telemetry::probe;
        let bind: String = var_or("BIND_ADDR", "0.0.0.0:8080".to_owned())?;
        probe::healthz(probe::loopback(&bind)?, probe::PROBE_TIMEOUT)?;
        return Ok(());
    }
    // Flushes traces and metrics when main returns (after graceful shutdown).
    let _telemetry = shipsure_telemetry::init("shipsure-api")?;

    let db = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::from_env()?,
        root_cert: env::var_os("DB_ROOT_CERT").map(Into::into),
        max_connections: var_or("DB_MAX_CONNECTIONS", 5)?,
        acquire_timeout: Duration::from_secs(var_or("DB_ACQUIRE_TIMEOUT_SECS", 3)?),
        require_tls: var_or("DB_REQUIRE_TLS", true)?,
    })?;
    let bind: String = var_or("BIND_ADDR", "0.0.0.0:8080".to_owned())?;
    let issuer = var("COGNITO_ISSUER")?;
    let pool_id = shipsure_api::auth::user_pool_id(&issuer)
        .ok_or(StartupError::Invalid("COGNITO_ISSUER"))?
        .to_owned();
    let auth = Arc::new(TokenValidator::remote(&issuer, &var("COGNITO_CLIENT_ID")?)?);
    let oidc = Arc::new(OidcClient::new(OidcConfig {
        domain: var("COGNITO_DOMAIN")?
            .parse()
            .map_err(|_| StartupError::Invalid("COGNITO_DOMAIN"))?,
        client_id: var("COGNITO_CLIENT_ID")?,
        // Injected by ECS from Secrets Manager; never logged.
        client_secret: env::var("COGNITO_CLIENT_SECRET").ok(),
        public_origin: var("PUBLIC_ORIGIN")?.trim_end_matches('/').to_owned(),
    })?);
    let state = AppState {
        db,
        auth,
        oidc,
        limiter: Arc::default(),
        directory: Arc::new(shipsure_providers_aws::CognitoDirectory::from_env(pool_id).await),
        github_webhook_secret: webhook_secret().await,
        // PREVIEW_KEY is injected by ECS from Secrets Manager; never logged.
        preview: shipsure_api::sessions::PreviewConfig::new(
            &env::var("PREVIEW_ORIGIN").unwrap_or_default(),
            env::var("PREVIEW_KEY").unwrap_or_default().as_bytes(),
        ),
        sandbox_limit: var_or("SANDBOX_LIMIT_PER_USER", 1)?,
        streams: std::sync::Arc::default(),
    };

    tracing::info!(%bind, "starting");
    HttpServer::new(move || app(state.clone()))
        .bind(&bind)?
        .client_request_timeout(Duration::from_secs(5))
        .client_disconnect_timeout(Duration::from_secs(1))
        .keep_alive(Duration::from_secs(30))
        .shutdown_timeout(25)
        .run()
        .await?;
    tracing::info!("stopped");
    Ok(())
}
