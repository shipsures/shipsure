//! Integration tests against real PostgreSQL in a container (docs/BRIEF.md §4).

use std::time::Duration;

use shipsure_db::testing::TestDatabase;
use shipsure_db::{PoolConfig, lazy_pool, migrate, ping, tenancy};

/// A test address, built from parts so secret scanning does not take it for
/// a real one.
#[cfg(test)]
fn test_email(local: &str) -> String {
    format!("{local}{}example.test", '@')
}

fn config(url: String) -> PoolConfig {
    PoolConfig {
        connect: shipsure_db::Connect::Url(url),
        max_connections: 2,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
        root_cert: None,
    }
}

#[tokio::test]
async fn migrations_apply_and_are_idempotent() {
    let db = TestDatabase::start().expect("database");
    let url = db.url.clone();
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
    let db = TestDatabase::start().expect("database");
    let url = db.url.clone();
    let pool = lazy_pool(&config(url)).expect("pool");
    ping(&pool, Duration::from_secs(5)).await.expect("ping");
}

#[tokio::test]
async fn ping_fails_fast_when_database_is_unreachable() {
    let pool = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Url("postgres://nobody:nothing@127.0.0.1:1/none".to_owned()),
        root_cert: None,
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

/// The application role can use the app's tables but cannot bypass RLS,
/// create objects or read the migration history (docs/BRIEF.md §5 Tenancy).
#[tokio::test]
async fn app_role_is_limited() {
    let db = TestDatabase::start().expect("database");
    let admin = lazy_pool(&config(db.url.clone())).expect("pool");
    migrate(&admin).await.expect("migrate");
    shipsure_db::set_app_role_password(&admin, "it's a test password; \"quoted\"")
        .await
        .expect("password");
    // Migrations and the password are idempotent.
    migrate(&admin).await.expect("migrate again");
    shipsure_db::set_app_role_password(&admin, "it's a test password; \"quoted\"")
        .await
        .expect("password again");

    let flags: (bool, bool, bool, bool) = shipsure_db::sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole FROM pg_roles WHERE rolname = $1",
    )
    .bind(shipsure_db::APP_ROLE)
    .fetch_one(&admin)
    .await
    .expect("role");
    assert_eq!(flags, (false, false, false, false));
    let owned: i64 =
        shipsure_db::sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE tableowner = $1")
            .bind(shipsure_db::APP_ROLE)
            .fetch_one(&admin)
            .await
            .expect("owned");
    assert_eq!(owned, 0);

    let app = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "postgres".to_owned(),
            user: shipsure_db::APP_ROLE.to_owned(),
            password: "it's a test password; \"quoted\"".to_owned(),
        },
        ..config(String::new())
    })
    .expect("app pool");

    let mut tx = app.begin().await.expect("begin");
    shipsure_db::outbox::enqueue(&mut tx, "ping", &serde_json::json!({}))
        .await
        .expect("insert as app");
    tx.commit().await.expect("commit");

    for forbidden in [
        "CREATE TABLE app_made (id int)",
        "SELECT * FROM _sqlx_migrations",
        "ALTER TABLE outbox ADD COLUMN x int",
        "DROP TABLE sessions",
        "CREATE ROLE sneaky",
    ] {
        let result = shipsure_db::sqlx::raw_sql(forbidden).execute(&app).await;
        assert!(result.is_err(), "app role could run: {forbidden}");
    }
}

#[test]
fn connection_settings_never_print_secrets() {
    let parts = shipsure_db::Connect::Parts {
        host: "db.internal".to_owned(),
        port: 5432,
        database: "shipsure".to_owned(),
        user: "shipsure_app".to_owned(),
        password: "hunter2-secret".to_owned(),
    };
    let url = shipsure_db::Connect::Url("postgres://u:hunter2-secret@h/db".to_owned());
    for printed in [format!("{parts:?}"), format!("{url:?}")] {
        assert!(!printed.contains("hunter2-secret"), "{printed}");
    }
}

/// Migrations must run as a role like the RDS master user: CREATEROLE and
/// database owner, but not a superuser and without BYPASSRLS or REPLICATION.
/// (The first staging deploy failed here: PostgreSQL 16+ refuses
/// `ALTER ROLE ... NOSUPERUSER NOBYPASSRLS` from such a role.)
#[tokio::test]
async fn migrations_run_as_a_non_superuser_like_rds() {
    let db = TestDatabase::start().expect("database");
    let root = lazy_pool(&config(db.url.clone())).expect("pool");
    for statement in [
        "CREATE ROLE migrator LOGIN PASSWORD 'migrator' CREATEROLE NOSUPERUSER NOBYPASSRLS NOREPLICATION",
        "CREATE DATABASE shipsure OWNER migrator",
    ] {
        sqlx::raw_sql(statement)
            .execute(&root)
            .await
            .expect(statement);
    }
    let migrator = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "shipsure".to_owned(),
            user: "migrator".to_owned(),
            password: "migrator".to_owned(),
        },
        ..config(String::new())
    })
    .expect("migrator pool");
    migrate(&migrator).await.expect("migrate as non-superuser");
    shipsure_db::set_app_role_password(&migrator, "app password")
        .await
        .expect("password as non-superuser");
    migrate(&migrator).await.expect("migrate again");

    let flags: (bool, bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolreplication, rolinherit FROM pg_roles WHERE rolname = $1",
    )
    .bind(shipsure_db::APP_ROLE)
    .fetch_one(&migrator)
    .await
    .expect("role");
    assert_eq!(flags, (false, false, false, false, false, false));

    // The SECURITY DEFINER lookups (migration 0004) run as this non-superuser
    // owner, which row-level security does not restrict (policies are not
    // forced), so sign-in and listing work as they will on RDS.
    let app = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "shipsure".to_owned(),
            user: shipsure_db::APP_ROLE.to_owned(),
            password: "app password".to_owned(),
        },
        ..config(String::new())
    })
    .expect("app pool");
    let user = tenancy::ensure_user(&app, "sub-rds", &test_email("rds"))
        .await
        .expect("first sign-in");
    assert_eq!(
        tenancy::ensure_user(&app, "sub-rds", &test_email("rds"))
            .await
            .expect("second sign-in"),
        user
    );
    let workspace = tenancy::create_workspace(&app, &user, "RDS AB")
        .await
        .expect("workspace");
    let listed = tenancy::list_workspaces(&app, &user).await.expect("list");
    assert_eq!(
        listed.iter().map(|w| &w.id).collect::<Vec<_>>(),
        [&workspace]
    );
}

/// Migration 0004 applied over the previous schema with data in it: the
/// thin slice's rows survive and its queries still work (AGENTS.md §6,
/// "test each migration against the previous schema with data in it").
#[tokio::test]
async fn migration_0004_keeps_the_previous_schema_working() {
    let db = TestDatabase::start().expect("database");
    let pool = lazy_pool(&config(db.url.clone())).expect("pool");
    // The previous release's migrations only. `migrations` is a hidden,
    // semver-exempt field; sqlx is pinned exactly (=0.9.1).
    let mut previous = sqlx::migrate!("./migrations");
    previous.migrations = previous
        .migrations
        .iter()
        .filter(|m| m.version < 4)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    previous.run(&pool).await.expect("migrations 1-3");
    let mut tx = pool.begin().await.expect("begin");
    shipsure_db::outbox::enqueue(&mut tx, "ping", &serde_json::json!({ "n": 1 }))
        .await
        .expect("outbox row");
    tx.commit().await.expect("commit");
    shipsure_db::sessions::create_session(&pool, &[7u8; 32], "sub-old", 3600)
        .await
        .expect("session row");

    migrate(&pool)
        .await
        .expect("migration 0004 over existing data");

    let outbox: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
        .fetch_one(&pool)
        .await
        .expect("outbox");
    assert_eq!(outbox, 1);
    assert_eq!(
        shipsure_db::sessions::touch_session(&pool, &[7u8; 32], 3600)
            .await
            .expect("touch"),
        Some("sub-old".to_owned())
    );
}

/// A pre-existing application role with a dangerous attribute stops the
/// migration instead of being trusted (fail closed).
#[tokio::test]
async fn migrations_refuse_an_over_privileged_app_role() {
    let db = TestDatabase::start().expect("database");
    let root = lazy_pool(&config(db.url.clone())).expect("pool");
    sqlx::raw_sql("CREATE ROLE shipsure_app NOLOGIN NOINHERIT BYPASSRLS")
        .execute(&root)
        .await
        .expect("create role");
    let err = migrate(&root).await.expect_err("must refuse");
    assert!(
        format!("{err:?}").contains("attribute it must not have"),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn restore_report_sees_migrations_and_handled_messages() {
    let db = TestDatabase::start().expect("database");
    let pool = lazy_pool(&config(db.url.clone())).expect("pool");
    migrate(&pool).await.expect("migrate");
    let empty = shipsure_db::restore_report(&pool).await.expect("report");
    assert_eq!(empty.migrations_applied, empty.migrations_expected);
    assert!(empty.migrations_expected >= 3);
    assert!(
        empty.verdict().is_err(),
        "a copy without data is not a usable restore"
    );

    sqlx::query(
        "INSERT INTO processed_messages (message_id, topic) VALUES (gen_random_uuid(), 'ping')",
    )
    .execute(&pool)
    .await
    .expect("insert");
    let report = shipsure_db::restore_report(&pool).await.expect("report");
    assert_eq!(report.processed_messages, 1);
    assert_eq!(report.verdict(), Ok(()));

    sqlx::query(
        "DELETE FROM _sqlx_migrations WHERE version = (SELECT max(version) FROM _sqlx_migrations)",
    )
    .execute(&pool)
    .await
    .expect("drop one migration record");
    let partial = shipsure_db::restore_report(&pool).await.expect("report");
    assert!(
        partial.verdict().is_err(),
        "a copy missing a migration is refused"
    );
}
