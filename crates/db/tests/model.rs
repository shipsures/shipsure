//! The model proxy's queries (M1.8, decision 0045; TM-015, TM-025),
//! against real PostgreSQL as the application role: a session is found only
//! in its own workspace; spend sums per session, per workspace and across
//! the platform; usage is append-only; the runner's messages and checkpoint
//! reports reach only active sessions; so does the agent's activity, which
//! its reply clears (decision 0052).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use shipsure_db::{
    Connect, PgPool, PoolConfig,
    builder::{self, StartOutcome},
    chat::{self, PostOutcome},
    lazy_pool, migrate,
    model::{self, ModelUsage, ReportedCheckpoint},
    set_app_role_password,
    tenancy::{self, NewProject, Scope},
    testing::TestDatabase,
};
use shipsure_domain::ids::{BuilderSessionId, ProjectId, UserId, WorkspaceId};

const PASSWORD: &str = "model-test-password";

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

async fn session(
    app: &PgPool,
    user: &UserId,
    ws: &WorkspaceId,
    project: &ProjectId,
) -> BuilderSessionId {
    match builder::start_session(app, user, ws, project, 5)
        .await
        .unwrap()
    {
        StartOutcome::Started(s) => Some(s.id),
        _ => None,
    }
    .expect("expected a start")
}

const SINCE: &str = "2000-01-01T00:00:00Z";

#[tokio::test]
async fn sessions_spend_and_usage_stay_in_their_workspace() {
    let db = TestDatabase::start().expect("database");
    let app = app_pool(&db).await;
    let (alice, wa, pa) = tenant(&app, "alice", true).await;
    let (bob, wb, pb) = tenant(&app, "bob", true).await;
    let sa = session(&app, &alice, &wa, &pa).await;
    let sb = session(&app, &bob, &wb, &pb).await;

    let found = model::session(&app, &wa, &sa)
        .await
        .unwrap()
        .expect("own session");
    assert!(found.active());
    assert_eq!(found.repository.as_deref(), Some("org/p-alice"));
    assert_eq!(found.working_branch, format!("work/{sa}"));
    // A credential for one workspace never reaches another's session.
    assert_eq!(model::session(&app, &wa, &sb).await.unwrap(), None);

    let usage = ModelUsage {
        input_tokens: 20_000,
        output_tokens: 1_000,
        input_cost: 9_000,
        output_cost: 1_800,
    };
    model::record_usage(&app, &wa, &sa, usage).await.unwrap();
    model::record_usage(&app, &wa, &sa, usage).await.unwrap();
    model::record_usage(&app, &wb, &sb, usage).await.unwrap();

    let a = model::spend(&app, &wa, &sa, SINCE).await.unwrap();
    assert_eq!(
        (a.session, a.workspace, a.platform),
        (21_600, 21_600, 32_400)
    );
    let b = model::spend(&app, &wb, &sb, SINCE).await.unwrap();
    assert_eq!(
        (b.session, b.workspace, b.platform),
        (10_800, 10_800, 32_400)
    );
    // The period starts later: nothing in it yet, for either sum.
    let later = model::spend(&app, &wa, &sa, "2999-01-01T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(
        (later.session, later.workspace, later.platform),
        (21_600, 0, 0)
    );
    // Usage rows are workspace-scoped: another workspace's session cannot
    // be charged to this one.
    assert!(model::record_usage(&app, &wa, &sb, usage).await.is_err());
}

#[tokio::test]
async fn the_runner_reads_and_writes_only_active_sessions() {
    let db = TestDatabase::start().expect("database");
    let app = app_pool(&db).await;
    let (alice, wa, pa) = tenant(&app, "alice", true).await;
    let (_bob, wb, _pb) = tenant(&app, "bob", true).await;
    let sa = session(&app, &alice, &wa, &pa).await;

    let PostOutcome::Posted(first) = model::post_agent_message(&app, &wa, &sa, "Klart!", "k1")
        .await
        .unwrap()
    else {
        panic!("expected a post");
    };
    assert_eq!(first.author, "agent");
    let PostOutcome::Replayed(again) = model::post_agent_message(&app, &wa, &sa, "Klart!", "k1")
        .await
        .unwrap()
    else {
        panic!("expected a replay");
    };
    assert_eq!(again.id, first.id);
    let listed = model::messages(&app, &wa, &sa, None, 10)
        .await
        .unwrap()
        .expect("session");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        model::messages(&app, &wb, &sa, None, 10).await.unwrap(),
        None
    );
    assert_eq!(
        model::post_agent_message(&app, &wb, &sa, "x", "k2")
            .await
            .unwrap(),
        PostOutcome::NoSession
    );

    let report = ReportedCheckpoint {
        commit_sha: "0123456789abcdef0123456789abcdef01234567",
        summary: "Lade till en kontaktsida",
        technical_summary: "Added frontend/contact.html and a link in the header.",
    };
    assert!(
        model::report_checkpoint(&app, &wa, &sa, report)
            .await
            .unwrap()
    );
    assert!(
        !model::report_checkpoint(&app, &wb, &sa, report)
            .await
            .unwrap()
    );

    assert!(
        builder::end_session(&app, &wa, &sa, "stopped", "test")
            .await
            .unwrap()
    );
    assert!(
        !model::session(&app, &wa, &sa)
            .await
            .unwrap()
            .unwrap()
            .active()
    );
    assert_eq!(
        model::post_agent_message(&app, &wa, &sa, "Sent", "k3")
            .await
            .unwrap(),
        PostOutcome::NotActive
    );
    assert!(
        !model::report_checkpoint(&app, &wa, &sa, report)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn activity_reaches_only_its_own_active_session_and_the_reply_clears_it() {
    let db = TestDatabase::start().expect("database");
    let app = app_pool(&db).await;
    let (alice, wa, pa) = tenant(&app, "alice", true).await;
    let (_bob, wb, _pb) = tenant(&app, "bob", true).await;
    let sa = session(&app, &alice, &wa, &pa).await;
    let scope = Scope::member(&alice, &wa);
    let activity = || async {
        chat::snapshot(&app, &scope, &sa, None, None, false)
            .await
            .unwrap()
            .expect("session")
            .activity
    };
    assert_eq!(activity().await, None);

    assert!(
        model::report_activity(&app, &wa, &sa, "reading")
            .await
            .unwrap()
    );
    let now = activity().await.expect("an activity");
    assert_eq!(now.kind, "reading");
    assert!(now.since.ends_with('Z'));
    // Another workspace cannot set it, and an unknown kind is refused by
    // the table.
    assert!(
        !model::report_activity(&app, &wb, &sa, "saving")
            .await
            .unwrap()
    );
    assert!(
        model::report_activity(&app, &wa, &sa, "dancing")
            .await
            .is_err()
    );
    assert_eq!(activity().await.map(|a| a.kind).as_deref(), Some("reading"));

    model::post_agent_message(&app, &wa, &sa, "Klart!", "k1")
        .await
        .unwrap();
    assert_eq!(activity().await, None);

    assert!(
        builder::end_session(&app, &wa, &sa, "stopped", "test")
            .await
            .unwrap()
    );
    assert!(
        !model::report_activity(&app, &wa, &sa, "thinking")
            .await
            .unwrap()
    );
}
