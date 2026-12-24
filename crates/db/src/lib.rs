//! SQLx access to the control-plane database: connection pool, readiness
//! check and versioned, forward-only migrations. Every workspace-scoped table
//! (from Phase 1) uses row-level security (docs/BRIEF.md §5 Tenancy).
#![forbid(unsafe_code)]

use std::time::Duration;

pub use sqlx;
pub use sqlx::PgPool;

pub mod builder;
pub mod chat;
pub mod model;
pub mod outbox;
pub mod sessions;
pub mod tenancy;
pub mod workspaces;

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

/// Where to connect. Deployed services get separate parts (ECS injects the
/// password from Secrets Manager); tests and local runs use a URL.
#[derive(Clone)]
pub enum Connect {
    /// A `postgres://` URL.
    Url(String),
    /// Host, port, database, user and password.
    Parts {
        /// Server host name.
        host: String,
        /// Server port.
        port: u16,
        /// Database name.
        database: String,
        /// User name.
        user: String,
        /// Password.
        password: String,
    },
}

impl std::fmt::Debug for Connect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the URL or password: either may hold credentials.
        match self {
            Self::Url(_) => f.write_str("Connect::Url(<redacted>)"),
            Self::Parts {
                host,
                port,
                database,
                user,
                ..
            } => f
                .debug_struct("Connect::Parts")
                .field("host", host)
                .field("port", port)
                .field("database", database)
                .field("user", user)
                .finish_non_exhaustive(),
        }
    }
}

impl Connect {
    /// `DATABASE_URL` if set, otherwise `DB_HOST`, `DB_PORT` (default 5432),
    /// `DB_NAME`, `DB_USER` and `DB_PASSWORD`.
    ///
    /// # Errors
    /// [`DbError::InvalidConfig`] naming no value, if a part is missing or
    /// the port is not a number.
    pub fn from_env() -> Result<Self, DbError> {
        if let Ok(url) = std::env::var("DATABASE_URL") {
            return Ok(Self::Url(url));
        }
        let var = |name: &str| std::env::var(name).map_err(|_| DbError::InvalidConfig);
        Ok(Self::Parts {
            host: var("DB_HOST")?,
            port: std::env::var("DB_PORT")
                .map_or(Ok(5432), |p| p.parse())
                .map_err(|_| DbError::InvalidConfig)?,
            database: var("DB_NAME")?,
            user: var("DB_USER")?,
            password: var("DB_PASSWORD")?,
        })
    }

    fn options(&self) -> Result<PgConnectOptions, DbError> {
        match self {
            Self::Url(url) => url.parse().map_err(|_| DbError::InvalidConfig),
            Self::Parts {
                host,
                port,
                database,
                user,
                password,
            } => Ok(PgConnectOptions::new()
                .host(host)
                .port(*port)
                .database(database)
                .username(user)
                .password(password)),
        }
    }
}

/// Pool settings.
#[derive(Debug, Clone)]
pub struct PoolConfig {
    /// Where to connect.
    pub connect: Connect,
    /// Maximum open connections.
    pub max_connections: u32,
    /// How long to wait for a free connection.
    pub acquire_timeout: Duration,
    /// Require TLS to the server and verify its certificate and host name
    /// (always true outside local tests).
    pub require_tls: bool,
    /// Extra trusted CA bundle (PEM), for example the Amazon RDS bundle.
    pub root_cert: Option<std::path::PathBuf>,
}

/// Build a pool that connects lazily, so the service starts (and answers
/// `/healthz`) even while the database is unreachable.
///
/// # Errors
/// [`DbError::InvalidConfig`] if the connection settings cannot be parsed.
pub fn lazy_pool(config: &PoolConfig) -> Result<PgPool, DbError> {
    let mut options = config.connect.options()?;
    if config.require_tls {
        options = options.ssl_mode(PgSslMode::VerifyFull);
    }
    if let Some(cert) = &config.root_cert {
        options = options.ssl_root_cert(cert);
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

/// What a database holds, for the restore drill (M0.8: a backup counts only
/// after a restore from it has been run). Read from a restored copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreReport {
    /// Migrations this build ships.
    pub migrations_expected: usize,
    /// Migrations recorded as applied successfully in the copy.
    pub migrations_applied: usize,
    /// Messages the worker had handled before the restore point.
    pub processed_messages: i64,
}

impl RestoreReport {
    /// The copy is usable: every migration is there and it holds data
    /// written before the restore point (the deploy's queue round trip).
    ///
    /// # Errors
    /// A plain-language reason when the copy is incomplete.
    pub fn verdict(&self) -> Result<(), String> {
        if self.migrations_applied != self.migrations_expected {
            return Err(format!(
                "{} of {} migrations in the restored copy",
                self.migrations_applied, self.migrations_expected
            ));
        }
        if self.processed_messages < 1 {
            return Err("no handled messages in the restored copy".to_owned());
        }
        Ok(())
    }
}

/// Read a [`RestoreReport`]. Runs as the migration role, which can read the
/// migration history.
///
/// # Errors
/// [`DbError::Database`] if a query fails.
pub async fn restore_report(pool: &PgPool) -> Result<RestoreReport, DbError> {
    let migrations_expected = sqlx::migrate!("./migrations").iter().count();
    let applied =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM _sqlx_migrations WHERE success"#)
            .fetch_one(pool)
            .await
            .map_err(DbError::Database)?;
    let processed_messages =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM processed_messages"#)
            .fetch_one(pool)
            .await
            .map_err(DbError::Database)?;
    Ok(RestoreReport {
        migrations_expected,
        migrations_applied: usize::try_from(applied).map_err(|_| DbError::InvalidConfig)?,
        processed_messages,
    })
}

/// The application's database role, created by migration 0003.
pub const APP_ROLE: &str = "shipsure_app";

/// Let the application role sign in with `password`. Run by the migration
/// task after [`migrate`], as the migration role. The password is passed as
/// a bound parameter to `format(%L)`, which quotes it as a literal.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn set_app_role_password(pool: &PgPool, password: &str) -> Result<(), DbError> {
    let statement: Option<String> = sqlx::query_scalar!(
        "SELECT format('ALTER ROLE shipsure_app WITH LOGIN PASSWORD %L', $1::text)",
        password
    )
    .fetch_one(pool)
    .await
    .map_err(DbError::Database)?;
    let statement = statement.ok_or(DbError::InvalidConfig)?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(statement))
        .execute(pool)
        .await
        .map_err(DbError::Database)?;
    Ok(())
}
