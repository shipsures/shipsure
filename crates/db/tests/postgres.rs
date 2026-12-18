//! Integration tests against real PostgreSQL in a container (docs/BRIEF.md §4).

use std::time::Duration;

use shipsure_db::{PoolConfig, lazy_pool, migrate, ping};
use testcontainers::{ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

async fn database() -> TestResult<(testcontainers::ContainerAsync<Postgres>, String)> {
    let container = Postgres::default().with_tag("18-alpine").start().await?;
    let port = container.get_host_port_ipv4(5432).await?;
    let url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");
    Ok((container, url))
}

fn config(url: String) -> PoolConfig {
    PoolConfig {
        url,
        max_connections: 2,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
    }
}

#[tokio::test]
async fn migrations_apply_and_are_idempotent() {
    let (_pg, url) = database().await.expect("database");
    let pool = lazy_pool(&config(url)).expect("pool");
    migrate(&pool).await.expect("first run");
    migrate(&pool).await.expect("second run is a no-op");
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables WHERE table_schema = 'public' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .expect("list tables");
    assert!(tables.contains(&"outbox".to_owned()));
    assert!(tables.contains(&"processed_messages".to_owned()));
}

#[tokio::test]
async fn ping_succeeds_when_database_answers() {
    let (_pg, url) = database().await.expect("database");
    let pool = lazy_pool(&config(url)).expect("pool");
    ping(&pool, Duration::from_secs(5)).await.expect("ping");
}

#[tokio::test]
async fn ping_fails_fast_when_database_is_unreachable() {
    let pool = lazy_pool(&PoolConfig {
        url: "postgres://nobody:nothing@127.0.0.1:1/none".to_owned(),
        max_connections: 1,
        acquire_timeout: Duration::from_millis(300),
        require_tls: false,
    })
    .expect("pool");
    assert!(ping(&pool, Duration::from_secs(2)).await.is_err());
}

#[test]
fn invalid_url_is_rejected_without_echoing_it() {
    let err =
        lazy_pool(&config("not a url with a secret: hunter2".to_owned())).expect_err("invalid");
    assert!(!err.to_string().contains("hunter2"));
}
