//! Builder sessions under row-level security (M1.6, TM-049, TM-052),
//! against real PostgreSQL as the application role: a session needs a
//! ready repository; one active sandbox per tester across workspaces; one
//! workspace never sees or stops another's sessions; a stopped session
//! never comes back; the reaper sees every active session.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use shipsure_db::{
    Connect, PgPool, PoolConfig,
    builder::{self, StartOutcome},
    lazy_pool, migrate, set_app_role_password,
    tenancy::{self, NewProject, Scope},
    testing::TestDatabase,
};
use shipsure_domain::ids::{ProjectId, UserId, WorkspaceId};

const PASSWORD: &str = "builder-test-password";

fn test_email(local: &str) -> String {
    format!("{local}{}example.test", '@')
}

async fn app_pool(db: &TestDatabase) -> PgPool {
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
    lazy_pool(&PoolConfig {
        connect: Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "postgres".to_owned(),
            user: shipsure_db::APP_ROLE.to_owned(),
            password: PASSWORD.to_owned(),
        },
        ..base
    })
    .expect("app pool")
}

async fn tenant(app: &PgPool, who: &str, ready: bool) -> (UserId, WorkspaceId, ProjectId) {
    let user = tenancy::ensure_user(app, &format!("sub-{who}"), &test_email(who))
        .await
        .expect("user");
    let ws = tenancy::create_workspace(app, &user, &format!("{who} AB"))
        .await
        .expect("workspace");
    let project = tenancy::create_project(
        app,
        &user,
        &ws,
        &NewProject {
            name: format!("Projekt {who}"),
            slug: format!("p-{who}"),
            backend: "rust-actix".to_owned(),
            web_kind: "static".to_owned(),
        },
    )
    .await
    .expect("project");
    if ready {
        tenancy::set_repository(app, &ws, &project, Some(&format!("org/p-{who}")), "ready")
            .await
            .expect("ready");
    }
    (user, ws, project)
}

fn started(outcome: StartOutcome) -> builder::SessionView {
    match outcome {
        StartOutcome::Started(s) => Some(s),
        _ => None,
    }
    .expect("expected a start")
}

#[tokio::test]
async fn sessions_need_a_ready_repository_and_respect_the_cap() {
    let db = TestDatabase::start().expect("database");
    let app = app_pool(&db).await;
    let (alice, wa, pa) = tenant(&app, "alice", true).await;
    let (_, _, not_ready) = tenant(&app, "carol", false).await;

    // Another workspace's project does not exist for alice.
    assert_eq!(
        builder::start_session(&app, &alice, &wa, &not_ready, 1)
            .await
            .unwrap(),
        StartOutcome::NoProject
    );

    let s = started(
        builder::start_session(&app, &alice, &wa, &pa, 1)
            .await
            .unwrap(),
    );
    assert_eq!(s.state, "starting");
    assert_eq!(s.working_branch, format!("work/{}", s.id.as_str()));
    // A second active sandbox for the same tester is refused, also from
    // another workspace she belongs to.
    assert_eq!(
        builder::start_session(&app, &alice, &wa, &pa, 1)
            .await
            .unwrap(),
        StartOutcome::Limit
    );
    let wa2 = tenancy::create_workspace(&app, &alice, "Alice två")
        .await
        .unwrap();
    let pa2 = tenancy::create_project(
        &app,
        &alice,
        &wa2,
        &NewProject {
            name: "Två".into(),
            slug: "tva".into(),
            backend: "rust-actix".into(),
            web_kind: "server".into(),
        },
    )
    .await
    .unwrap();
    tenancy::set_repository(&app, &wa2, &pa2, Some("org/tva"), "ready")
        .await
        .unwrap();
    assert_eq!(
        builder::start_session(&app, &alice, &wa2, &pa2, 1)
            .await
            .unwrap(),
        StartOutcome::Limit
    );

    // Once the first ends, a new one may start; the ended one stays ended.
    assert!(
        builder::end_session(&app, &wa, &s.id, "stopped", "idle")
            .await
            .unwrap()
    );
    assert!(
        !builder::end_session(&app, &wa, &s.id, "failed", "late")
            .await
            .unwrap()
    );
    assert!(
        !builder::set_sandbox(&app, &wa, &s.id, "arn:task/x", "running")
            .await
            .unwrap()
    );
    let again = started(
        builder::start_session(&app, &alice, &wa2, &pa2, 1)
            .await
            .unwrap(),
    );
    let view = builder::touch_session(&app, &Scope::member(&alice, &wa), &s.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.state, "stopped");
    assert_eq!(view.stop_reason.as_deref(), Some("idle"));

    // A project whose repository is not ready cannot start a session.
    let (carol, wc, pc) = tenant(&app, "dave", false).await;
    assert_eq!(
        builder::start_session(&app, &carol, &wc, &pc, 1)
            .await
            .unwrap(),
        StartOutcome::RepositoryNotReady
    );

    // The worker sees the session's repository and records its sandbox.
    let start = builder::session_for_start(&app, &wa2, &again.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(start.repository, "org/tva");
    assert_eq!(start.web_kind, "server");
    assert!(
        builder::set_sandbox(&app, &wa2, &again.id, "arn:task/y", "running")
            .await
            .unwrap()
    );
    let active = builder::active_sessions(&app).await.unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].id, again.id);
    assert_eq!(active[0].sandbox.as_deref(), Some("arn:task/y"));
    assert!(active[0].idle_seconds >= 0 && active[0].age_seconds >= 0);
}

#[tokio::test]
async fn one_workspace_never_sees_or_stops_anothers_sessions() {
    let db = TestDatabase::start().expect("database");
    let app = app_pool(&db).await;
    let (alice, wa, pa) = tenant(&app, "alice", true).await;
    let (bob, wb, _) = tenant(&app, "bob", true).await;
    let s = started(
        builder::start_session(&app, &alice, &wa, &pa, 1)
            .await
            .unwrap(),
    );

    // Bob, in his workspace, cannot read, touch or stop alice's session,
    // and the worker scope of his workspace cannot see it either.
    assert!(
        builder::touch_session(&app, &Scope::member(&bob, &wb), &s.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(!builder::request_stop(&app, &bob, &wb, &s.id).await.unwrap());
    assert!(
        builder::session_for_start(&app, &wb, &s.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        !builder::set_sandbox(&app, &wb, &s.id, "arn:task/z", "running")
            .await
            .unwrap()
    );
    assert!(
        !builder::end_session(&app, &wb, &s.id, "stopped", "x")
            .await
            .unwrap()
    );
    // (Bob naming alice's workspace is refused by the API's route gate,
    // which checks membership first: apps/api/tests/workspaces.rs.)

    // Alice can.
    assert!(
        builder::touch_session(&app, &Scope::member(&alice, &wa), &s.id)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        builder::request_stop(&app, &alice, &wa, &s.id)
            .await
            .unwrap()
    );
}
