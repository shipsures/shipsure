//! Start the backend: JSON logs, configuration from the environment,
//! migrations, then the HTTP server with graceful shutdown.
#![forbid(unsafe_code)]

use std::{env, time::Duration};

use actix_web::HttpServer;
use app::{AppState, Config, app, platform::Platform};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("{0} is not set")]
    Missing(&'static str),
    #[error("database: {0}")]
    Database(#[from] sqlx::Error),
    #[error("migrations: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("platform SDK: {0}")]
    Platform(#[from] app::platform::Error),
    #[error("state: {0}")]
    State(#[from] app::error::AppError),
    #[error("server: {0}")]
    Io(#[from] std::io::Error),
}

fn var(name: &'static str) -> Result<String, StartupError> {
    env::var(name).map_err(|_| StartupError::Missing(name))
}

#[actix_web::main]
async fn main() -> Result<(), StartupError> {
    // One JSON object per line on standard output; the request id comes
    // from the request logging middleware.
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_env("LOG_LEVEL").unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let db = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(3))
        .connect(&var("DATABASE_URL")?)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    let config = Config {
        app_origin: var("APP_ORIGIN")?.trim_end_matches('/').to_owned(),
    };
    let state = AppState::new(db, Platform::from_env()?, config)?;
    let port = env::var("PORT").unwrap_or_else(|_| "8080".to_owned());

    tracing::info!(%port, "starting");
    HttpServer::new(move || app(state.clone()))
        .bind(("0.0.0.0", port.parse().unwrap_or(8080)))?
        .client_request_timeout(Duration::from_secs(5))
        .shutdown_timeout(25)
        .run()
        .await?;
    tracing::info!("stopped");
    Ok(())
}
