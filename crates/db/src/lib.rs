//! SQLx access to the control-plane database: connection pool, readiness
//! check and versioned, forward-only migrations. Every workspace-scoped table
//! (from Phase 1) uses row-level security (docs/BRIEF.md §5 Tenancy).
#![forbid(unsafe_code)]

use std::time::Duration;

pub use sqlx;
pub use sqlx::PgPool;

pub mod outbox;
pub mod sessions;

#[cfg(feature = "testing")]
pub mod testing;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};

/// Database errors, without connection strings or credentials.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The connection string could not be parsed.
    #[error("invalid database configuration")]
    InvalidConfig,
    /// The database did not answer in time.
    #[error("database timed out")]
    Timeout,
    /// The database answered with an error.
    #[error("database error")]
    Database(#[source] sqlx::Error),
    /// A migration failed.
    #[error("migration failed")]
    Migration(#[source] sqlx::migrate::MigrateError),
}

/// Pool settings.
#[derive(Debug, Clone)]
pub struct PoolConfig {
    /// `postgres://` URL.
    pub url: String,
    /// Maximum open connections.
    pub max_connections: u32,
    /// How long to wait for a free connection.
    pub acquire_timeout: Duration,
    /// Require TLS to the server (always true outside local tests).
    pub require_tls: bool,
}

/// Build a pool that connects lazily, so the service starts (and answers
/// `/healthz`) even while the database is unreachable.
///
/// # Errors
/// [`DbError::InvalidConfig`] if the URL cannot be parsed.
pub fn lazy_pool(config: &PoolConfig) -> Result<PgPool, DbError> {
    let mut options: PgConnectOptions = config.url.parse().map_err(|_| DbError::InvalidConfig)?;
    if config.require_tls {
        options = options.ssl_mode(PgSslMode::VerifyFull);
    }
    Ok(PgPoolOptions::new()
        .max_connections(config.max_connections)
        .acquire_timeout(config.acquire_timeout)
        .connect_lazy_with(options))
}

/// Check that the database answers within `timeout`.
///
/// # Errors
/// [`DbError::Timeout`] or [`DbError::Database`].
pub async fn ping(pool: &PgPool, timeout: Duration) -> Result<(), DbError> {
    tokio::time::timeout(timeout, sqlx::query("SELECT 1").execute(pool))
        .await
        .map_err(|_| DbError::Timeout)?
        .map(|_| ())
        .map_err(DbError::Database)
}

/// Apply all pending migrations. Runs as the migration role, never as the
/// application role (docs/BRIEF.md §5 Tenancy).
///
/// # Errors
/// [`DbError::Migration`] if a migration fails.
pub async fn migrate(pool: &PgPool) -> Result<(), DbError> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(DbError::Migration)
}
