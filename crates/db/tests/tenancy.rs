//! Tenancy under row-level security (M1.1, threat TM-008, TM-018), against
//! real PostgreSQL, always as the application role.

use std::time::Duration;

use shipsure_db::{
    Connect, PgPool, PoolConfig, lazy_pool, migrate, set_app_role_password,
    sqlx::{self, Row},
    tenancy::{self, NewProject, Scope, new_id},
    testing::TestDatabase,
};
use shipsure_domain::{
    Role,
    ids::{UserId, WorkspaceId},
};

/// A test address, built from parts so secret scanning does not take it for
/// a real one.
#[cfg(test)]
fn test_email(local: &str) -> String {
    format!("{local}{}example.test", '@')
}

const PASSWORD: &str = "tenancy-test-password";

struct Fixture {
    _db: TestDatabase,
    app: PgPool,
}

#[cfg(test)]
async fn fixture() -> Fixture {
    let db = TestDatabase::start().expect("database");
    let base = PoolConfig {
        connect: Connect::Url(db.url.clone()),
        max_connections: 4,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
        root_cert: None,
    };
    let admin = lazy_pool(&base).expect("admin pool");
    migrate(&admin).await.expect("migrate");
    set_app_role_password(&admin, PASSWORD)
        .await
        .expect("password");
    let app = lazy_pool(&PoolConfig {
        connect: Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "postgres".to_owned(),
            user: shipsure_db::APP_ROLE.to_owned(),
            password: PASSWORD.to_owned(),
        },
        ..base
    })
    .expect("app pool");
    Fixture { _db: db, app }
}

#[cfg(test)]
fn project(slug: &str) -> NewProject {
    NewProject {
        name: format!("Projekt {slug}"),
        slug: slug.to_owned(),
        backend: "rust-actix".to_owned(),
        web_kind: "static".to_owned(),
    }
}

/// Two users, each owning one workspace with one project.
#[cfg(test)]
async fn two_tenants(app: &PgPool) -> (UserId, WorkspaceId, UserId, WorkspaceId) {
    let alice = tenancy::ensure_user(app, "sub-alice", &test_email("a"))
        .await
        .expect("alice");
    let bob = tenancy::ensure_user(app, "sub-bob", &test_email("b"))
        .await
        .expect("bob");
    let wa = tenancy::create_workspace(app, &alice, "Alice AB")
        .await
        .expect("ws a");
    let wb = tenancy::create_workspace(app, &bob, "Bob AB")
        .await
        .expect("ws b");
    tenancy::create_project(app, &alice, &wa, &project("butik"))
        .await
        .expect("project a");
    tenancy::create_project(app, &bob, &wb, &project("bokning"))
        .await
        .expect("project b");
    (alice, wa, bob, wb)
}

const SCOPED_TABLES: [&str; 9] = [
    "users",
    "workspaces",
    "memberships",
    "invitations",
    "projects",
    "builder_sessions",
    "messages",
    "usage_events",
    "audit_events",
];

#[cfg(test)]
async fn count(app: &PgPool, scope: &Scope, table: &str) -> i64 {
    let mut tx = tenancy::begin(app, scope).await.expect("begin");
    let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(&mut *tx)
        .await
        .expect("count");
    tx.rollback().await.expect("rollback");
    n
}

#[tokio::test]
async fn without_a_scope_every_table_is_empty() {
    let f = fixture().await;
    two_tenants(&f.app).await;
    for table in SCOPED_TABLES {
        assert_eq!(count(&f.app, &Scope::default(), table).await, 0, "{table}");
        // Outside any transaction-local setting, too.
        let n: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&f.app)
                .await
                .expect("count");
        assert_eq!(n, 0, "{table} without a transaction");
    }
}

#[tokio::test]
async fn one_workspace_cannot_see_another() {
    let f = fixture().await;
    let (alice, wa, bob, wb) = two_tenants(&f.app).await;

    let a = tenancy::list_projects(&f.app, &Scope::member(&alice, &wa))
        .await
        .expect("a");
    let b = tenancy::list_projects(&f.app, &Scope::member(&bob, &wb))
        .await
        .expect("b");
    assert_eq!(
        a.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(),
        ["butik"]
    );
    assert_eq!(
        b.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(),
        ["bokning"]
    );

    // Alice naming Bob's workspace in her scope sees nothing of it unless she
    // is a member: the API checks membership before scoping (M1.2), and the
    // database still shows only rows of the named workspace.
    for table in ["projects", "audit_events", "memberships"] {
        let mut tx = tenancy::begin(&f.app, &Scope::member(&alice, &wa))
            .await
            .expect("begin");
        let leaked: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE workspace_id = $1"
        )))
        .bind(wb.as_str())
        .fetch_one(&mut *tx)
        .await
        .expect("count");
        assert_eq!(leaked, 0, "{table} leaked across workspaces");
        tx.rollback().await.expect("rollback");
    }

    let listed = tenancy::list_workspaces(&f.app, &alice)
        .await
        .expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, wa);
    assert_eq!(listed[0].role, Role::Owner);
    assert_eq!(
        tenancy::membership_role(&f.app, &alice, &wb)
            .await
            .expect("role"),
        None
    );
}

#[tokio::test]
async fn writes_into_another_workspace_are_refused() {
    let f = fixture().await;
    let (alice, wa, _bob, wb) = two_tenants(&f.app).await;
    let scope = Scope::member(&alice, &wa);

    let attempts = [
        format!(
            "INSERT INTO projects (id, workspace_id, name, slug, backend, web_kind) VALUES ('{}', '{}', 'x', 'x', 'rust-actix', 'static')",
            new_id::<shipsure_domain::ids::Project>(),
            wb
        ),
        format!(
            "INSERT INTO memberships (workspace_id, user_id, role) VALUES ('{wb}', '{alice}', 'owner')"
        ),
        format!(
            "INSERT INTO audit_events (id, workspace_id, actor, action, subject) VALUES ('{}', '{wb}', 'x', 'forged', 'x')",
            new_id::<shipsure_domain::ids::AuditEvent>()
        ),
        format!("UPDATE workspaces SET name = 'taken' WHERE id = '{wb}'"),
    ];
    for sql in attempts {
        let mut tx = tenancy::begin(&f.app, &scope).await.expect("begin");
        let result = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&mut *tx)
            .await;
        match result {
            Err(_) => {}
            // An UPDATE that matches no visible row affects nothing.
            Ok(done) => assert_eq!(done.rows_affected(), 0, "succeeded: {sql}"),
        }
        tx.rollback().await.ok();
    }
    let names = tenancy::list_workspaces(&f.app, &_bob)
        .await
        .expect("bob's");
    assert_eq!(names[0].name, "Bob AB");
    assert_eq!(
        tenancy::membership_role(&f.app, &alice, &wb)
            .await
            .expect("role"),
        None
    );
}

#[tokio::test]
async fn audit_usage_and_messages_are_append_only() {
    let f = fixture().await;
    let (alice, wa, _, _) = two_tenants(&f.app).await;
    let scope = Scope::member(&alice, &wa);
    for sql in [
        "UPDATE audit_events SET action = 'rewritten'",
        "DELETE FROM audit_events",
        "UPDATE usage_events SET quantity = 0",
        "DELETE FROM usage_events",
        "UPDATE messages SET content = 'x'",
        "DELETE FROM messages",
        "TRUNCATE audit_events",
    ] {
        let mut tx = tenancy::begin(&f.app, &scope).await.expect("begin");
        let result = sqlx::raw_sql(sql).execute(&mut *tx).await;
        assert!(result.is_err(), "app role could run: {sql}");
        tx.rollback().await.ok();
    }
    let mut tx = tenancy::begin(&f.app, &scope).await.expect("begin");
    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_events ORDER BY id")
        .fetch_all(&mut *tx)
        .await
        .expect("audit");
    assert_eq!(actions, ["workspace.created", "project.created"]);
}

#[tokio::test]
async fn row_level_security_cannot_be_switched_off() {
    let f = fixture().await;
    let (alice, wa, _, _) = two_tenants(&f.app).await;
    let mut tx = tenancy::begin(&f.app, &Scope::member(&alice, &wa))
        .await
        .expect("begin");
    sqlx::raw_sql("SET LOCAL row_security = off")
        .execute(&mut *tx)
        .await
        .expect("set");
    // With row_security off, PostgreSQL refuses a query that policies would
    // filter instead of returning unfiltered rows.
    assert!(
        sqlx::raw_sql("SELECT * FROM projects")
            .execute(&mut *tx)
            .await
            .is_err()
    );
    tx.rollback().await.ok();

    for sql in [
        "ALTER TABLE projects DISABLE ROW LEVEL SECURITY",
        "DROP POLICY projects_workspace ON projects",
        "ALTER ROLE shipsure_app BYPASSRLS",
    ] {
        assert!(
            sqlx::raw_sql(sql).execute(&f.app).await.is_err(),
            "app role could run: {sql}"
        );
    }
}

#[tokio::test]
async fn a_session_cannot_point_at_another_workspaces_project() {
    let f = fixture().await;
    let (alice, wa, bob, wb) = two_tenants(&f.app).await;
    let bobs_project = tenancy::list_projects(&f.app, &Scope::member(&bob, &wb))
        .await
        .expect("list")
        .remove(0)
        .id;
    let session = new_id::<shipsure_domain::ids::BuilderSession>();
    let body = &session.as_str()[4..];
    let mut tx = tenancy::begin(&f.app, &Scope::member(&alice, &wa))
        .await
        .expect("begin");
    let result = sqlx::query(
        "INSERT INTO builder_sessions (id, workspace_id, project_id, working_branch) VALUES ($1, $2, $3, $4)",
    )
    .bind(session.as_str())
    .bind(wa.as_str())
    .bind(bobs_project.as_str())
    .bind(format!("work/ses_{body}"))
    .execute(&mut *tx)
    .await;
    assert!(result.is_err(), "session in A referencing B's project");
}

#[tokio::test]
async fn the_lookups_reveal_only_one_id() {
    let f = fixture().await;
    let (alice, _wa, _, _) = two_tenants(&f.app).await;
    assert_eq!(
        tenancy::ensure_user(&f.app, "sub-alice", &test_email("a"))
            .await
            .expect("again"),
        alice,
        "the same subject maps to the same user"
    );
    let row = sqlx::query("SELECT app_user_id_for_subject('sub-nobody') AS id")
        .fetch_one(&f.app)
        .await
        .expect("lookup");
    assert!(
        row.try_get::<Option<String>, _>("id")
            .expect("column")
            .is_none()
    );
    // No invitation exists, so the invitation lookup finds nothing.
    let row = sqlx::query("SELECT app_invitation_workspace(decode(repeat('00', 32), 'hex')) AS ws")
        .fetch_one(&f.app)
        .await
        .expect("lookup");
    assert!(
        row.try_get::<Option<String>, _>("ws")
            .expect("column")
            .is_none()
    );
}

#[tokio::test]
async fn ids_are_checked_by_the_database() {
    let f = fixture().await;
    let alice = tenancy::ensure_user(&f.app, "sub-alice", &test_email("a"))
        .await
        .expect("alice");
    let mut tx = tenancy::begin(&f.app, &Scope::user(&alice))
        .await
        .expect("begin");
    sqlx::query("SELECT set_config('app.workspace_id', 'ws_not-a-valid-id', true)")
        .execute(&mut *tx)
        .await
        .expect("set");
    let result = sqlx::query("INSERT INTO workspaces (id, name) VALUES ('ws_not-a-valid-id', 'x')")
        .execute(&mut *tx)
        .await;
    assert!(result.is_err(), "malformed id accepted");
}
