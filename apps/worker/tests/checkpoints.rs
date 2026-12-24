//! Checkpoints and undo end to end (M1.7, TM-051), against a local
//! stand-in for GitHub's Git data API that refuses any branch update that
//! is not a fast-forward, as the organisation's ruleset does. The seeded
//! checkpoint changes the page title; undoing it adds a commit that brings
//! the old title back, and every earlier commit stays on the branch.

use std::{collections::HashMap, net::TcpListener, path::Path, sync::Mutex, time::Duration};

use actix_web::{App, HttpRequest, HttpResponse, HttpServer, web};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use shipsure_db::{PgPool, chat, tenancy, testing::TestDatabase};
use shipsure_domain::ids::{BuilderSessionId, WorkspaceId};
use shipsure_github::GitHub;
use shipsure_providers::queue::memory::MemoryQueue;
use shipsure_worker::{
    PlatformHandler, checkpoints, consume_once, relay_once, repositories::Repositories,
    templates::Templates,
};

#[cfg(test)]
mod common;
#[cfg(test)]
use common::{credentials, pool};

const PAGE: &str = "<!doctype html><html><head><title>App</title></head></html>";

/// Commits (id → tree, parents), trees (id → the page's text), branches.
#[cfg(test)]
#[derive(Default)]
struct Git {
    commits: Mutex<HashMap<String, (String, Vec<String>)>>,
    trees: Mutex<HashMap<String, String>>,
    blobs: Mutex<HashMap<String, String>>,
    branches: Mutex<HashMap<String, String>>,
    refused: Mutex<u32>,
    next: Mutex<u32>,
}

#[cfg(test)]
impl Git {
    /// A new object id: 40 hexadecimal characters, unique for any kind.
    fn id(&self, _kind: char) -> String {
        let mut n = self.next.lock().expect("lock");
        *n += 1;
        format!("{:040x}", *n)
    }

    fn with_branch(branch: &str) -> Self {
        let git = Self::default();
        let tree = git.id('t');
        let commit = git.id('c');
        git.trees
            .lock()
            .expect("lock")
            .insert(tree.clone(), PAGE.into());
        git.commits
            .lock()
            .expect("lock")
            .insert(commit.clone(), (tree, vec![]));
        git.branches
            .lock()
            .expect("lock")
            .insert(branch.into(), commit);
        git
    }

    fn page_on(&self, branch: &str) -> String {
        let head = self.branches.lock().expect("lock")[branch].clone();
        let tree = self.commits.lock().expect("lock")[&head].0.clone();
        self.trees.lock().expect("lock")[&tree].clone()
    }

    /// Commits reachable from the branch head, newest first.
    fn history(&self, branch: &str) -> Vec<String> {
        let commits = self.commits.lock().expect("lock");
        let mut out = Vec::new();
        let mut at = self.branches.lock().expect("lock").get(branch).cloned();
        while let Some(c) = at {
            at = commits[&c].1.first().cloned();
            out.push(c);
        }
        out
    }
}

#[cfg(test)]
async fn handle(git: web::Data<Git>, req: HttpRequest, body: web::Bytes) -> HttpResponse {
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let path = req.path().to_owned();
    let parts: Vec<&str> = path.split('/').collect();
    match (req.method().as_str(), parts.as_slice()) {
        ("POST", ["", "app", "installations", "7", "access_tokens"]) => {
            HttpResponse::Created().json(json!({ "token": "ghs_test" }))
        }
        (
            "GET",
            [
                "",
                "repos",
                "apps-org",
                _,
                "git",
                "ref",
                "heads",
                "work",
                ses,
            ],
        ) => {
            match git
                .branches
                .lock()
                .expect("lock")
                .get(&format!("work/{ses}"))
            {
                Some(sha) => HttpResponse::Ok().json(json!({ "object": { "sha": sha } })),
                None => HttpResponse::NotFound().finish(),
            }
        }
        ("GET", ["", "repos", "apps-org", _, "git", "commits", sha]) => {
            match git.commits.lock().expect("lock").get(*sha) {
                Some((tree, parents)) => HttpResponse::Ok().json(json!({
                    "tree": { "sha": tree },
                    "parents": parents.iter().map(|p| json!({ "sha": p })).collect::<Vec<_>>(),
                })),
                None => HttpResponse::NotFound().finish(),
            }
        }
        (
            "GET",
            [
                "",
                "repos",
                "apps-org",
                _,
                "contents",
                "frontend",
                "index.html",
            ],
        ) => {
            let at = req.query_string().strip_prefix("ref=").unwrap_or_default();
            let Some((tree, _)) = git.commits.lock().expect("lock").get(at).cloned() else {
                return HttpResponse::NotFound().finish();
            };
            let page = git.trees.lock().expect("lock")[&tree].clone();
            // GitHub wraps base64 at 60 characters.
            let encoded = STANDARD.encode(page);
            let wrapped: Vec<String> = encoded
                .as_bytes()
                .chunks(60)
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect();
            HttpResponse::Ok().json(json!({ "content": wrapped.join("\n") }))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "blobs"]) => {
            let id = git.id('b');
            let bytes = STANDARD
                .decode(json["content"].as_str().unwrap_or_default())
                .unwrap_or_default();
            git.blobs
                .lock()
                .expect("lock")
                .insert(id.clone(), String::from_utf8_lossy(&bytes).into_owned());
            HttpResponse::Created().json(json!({ "sha": id }))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "trees"]) => {
            let blob = json["tree"][0]["sha"].as_str().unwrap_or_default();
            let page = git.blobs.lock().expect("lock")[blob].clone();
            let id = git.id('t');
            git.trees.lock().expect("lock").insert(id.clone(), page);
            HttpResponse::Created().json(json!({ "sha": id }))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "commits"]) => {
            let id = git.id('c');
            let parents = json["parents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p.as_str().map(str::to_owned))
                .collect();
            git.commits.lock().expect("lock").insert(
                id.clone(),
                (json["tree"].as_str().unwrap_or_default().into(), parents),
            );
            HttpResponse::Created().json(json!({ "sha": id }))
        }
        (
            "PATCH",
            [
                "",
                "repos",
                "apps-org",
                _,
                "git",
                "refs",
                "heads",
                "work",
                ses,
            ],
        ) => {
            let branch = format!("work/{ses}");
            let new = json["sha"].as_str().unwrap_or_default().to_owned();
            let head = git.branches.lock().expect("lock").get(&branch).cloned();
            let parent = git
                .commits
                .lock()
                .expect("lock")
                .get(&new)
                .and_then(|(_, p)| p.first().cloned());
            // The ruleset: no force, only fast-forwards.
            if json["force"] != json!(false) || parent != head {
                *git.refused.lock().expect("lock") += 1;
                return HttpResponse::UnprocessableEntity().finish();
            }
            git.branches.lock().expect("lock").insert(branch, new);
            HttpResponse::Ok().json(json!({}))
        }
        _ => HttpResponse::NotFound().finish(),
    }
}

#[cfg(test)]
fn github(git: web::Data<Git>) -> GitHub {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let server = HttpServer::new(move || {
        App::new()
            .app_data(git.clone())
            .default_service(web::to(handle))
    })
    .listen(listener)
    .expect("listen")
    .workers(1)
    .run();
    actix_web::rt::spawn(server);
    GitHub::with_api(
        &format!("http://127.0.0.1:{port}"),
        "apps-org",
        credentials(),
        false,
    )
    .expect("client")
}

#[cfg(test)]
async fn session(pool: &PgPool, repository: &str) -> (WorkspaceId, BuilderSessionId) {
    let user = tenancy::ensure_user(pool, "sub-1", &format!("ada{}example.test", '@'))
        .await
        .expect("user");
    let workspace = tenancy::create_workspace(pool, &user, "A")
        .await
        .expect("workspace");
    let project = tenancy::create_project(
        pool,
        &user,
        &workspace,
        &tenancy::NewProject {
            name: "E2E Butik".into(),
            slug: "e2e-butik".into(),
            backend: "rust-actix".into(),
            web_kind: "static".into(),
        },
    )
    .await
    .expect("project");
    tenancy::set_repository(pool, &workspace, &project, Some(repository), "ready")
        .await
        .expect("ready");
    let started = shipsure_db::builder::start_session(pool, &user, &workspace, &project, 1)
        .await
        .expect("start");
    let shipsure_db::builder::StartOutcome::Started(s) = started else {
        unreachable!("the session starts")
    };
    for sql in [
        "UPDATE builder_sessions SET state = 'running'",
        "DELETE FROM outbox",
    ] {
        shipsure_db::sqlx::query(sql)
            .execute(pool)
            .await
            .expect("running");
    }
    (workspace, s.id)
}

#[cfg(test)]
/// A pool as the application role, as the worker connects in production
/// (row-level security applies). Call after [`pool`] has migrated.
async fn app_pool(db: &TestDatabase, admin: &PgPool) -> PgPool {
    const PASSWORD: &str = "worker-test-password";
    shipsure_db::set_app_role_password(admin, PASSWORD)
        .await
        .expect("password");
    shipsure_db::lazy_pool(&shipsure_db::PoolConfig {
        connect: shipsure_db::Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "postgres".to_owned(),
            user: shipsure_db::APP_ROLE.to_owned(),
            password: PASSWORD.to_owned(),
        },
        root_cert: None,
        max_connections: 4,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
    })
    .expect("app pool")
}

#[cfg(test)]
fn handler(pool: &PgPool, github: GitHub) -> PlatformHandler {
    PlatformHandler {
        pool: pool.clone(),
        repositories: Repositories::new(
            Some(github),
            Templates::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates"))
                .expect("templates"),
        ),
        sessions: None,
    }
}

#[actix_web::test]
async fn a_seeded_checkpoint_is_undone_with_a_new_commit() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let (workspace, sid) = session(&pool, "apps-org/e2e-butik-1a2b3c4d").await;
    let branch = format!("work/{sid}");
    let git = web::Data::new(Git::with_branch(&branch));
    let gh = github(git.clone());

    // The deploy's seed: the title changes and a checkpoint is recorded.
    let chk = checkpoints::seed(&pool, &gh, &workspace, &sid)
        .await
        .expect("seed");
    assert!(git.page_on(&branch).contains(checkpoints::SEED_TITLE_AFTER));
    let seeded_head = git.history(&branch)[0].clone();
    let scope = tenancy::Scope {
        user: None,
        workspace: Some(workspace.clone()),
    };
    let listed = chat::list_checkpoints(&pool, &scope, &sid, None, 100)
        .await
        .expect("list")
        .expect("session");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, chk);
    assert_eq!(listed[0].summary, checkpoints::SEED_SUMMARY);

    // Undo through the queue, as the API asks for it.
    let user = shipsure_db::sqlx::query_scalar::<_, String>("SELECT id FROM users")
        .fetch_one(&pool)
        .await
        .expect("user");
    let user = shipsure_domain::ids::UserId::parse(&user).expect("id");
    assert_eq!(
        chat::request_undo(&pool, &user, &workspace, &sid, &chk)
            .await
            .expect("undo"),
        chat::UndoOutcome::Queued
    );
    let queue = MemoryQueue::default();
    let handler = handler(&pool, gh);
    relay_once(&pool, &queue).await.expect("relay");
    assert_eq!(
        consume_once(&pool, &queue, &handler, Duration::ZERO)
            .await
            .expect("consume")
            .handled,
        1
    );
    assert!(git.page_on(&branch).contains("<title>App</title>"));
    let history = git.history(&branch);
    assert_eq!(history.len(), 3, "start, seeded change, undo");
    assert_eq!(history[1], seeded_head, "the change stays on the branch");
    assert_eq!(*git.refused.lock().expect("lock"), 0);
    let listed = chat::list_checkpoints(&pool, &scope, &sid, None, 100)
        .await
        .expect("list")
        .expect("session");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1].kind, "undo");
    assert_eq!(listed[1].undoes.as_ref(), Some(&chk));
    assert_eq!(listed[1].summary, checkpoints::SEED_SUMMARY);

    // Undoing again changes nothing: the branch already has that state.
    chat::request_undo(&pool, &user, &workspace, &sid, &chk)
        .await
        .expect("undo");
    relay_once(&pool, &queue).await.expect("relay");
    consume_once(&pool, &queue, &handler, Duration::ZERO)
        .await
        .expect("consume");
    assert_eq!(git.history(&branch).len(), 3);
    assert_eq!(
        chat::list_checkpoints(&pool, &scope, &sid, None, 100)
            .await
            .expect("list")
            .expect("session")
            .len(),
        2
    );
    let audited = shipsure_db::sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM audit_events WHERE action IN ('checkpoint.recorded', 'checkpoint.undone')",
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audited, 2);
}

#[actix_web::test]
async fn only_browser_test_repositories_can_be_seeded() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let (workspace, sid) = session(&pool, "apps-org/butik-1a2b3c4d").await;
    let git = web::Data::new(Git::with_branch(&format!("work/{sid}")));
    let error = checkpoints::seed(&pool, &github(git.clone()), &workspace, &sid)
        .await
        .expect_err("refused");
    assert!(error.to_string().contains("browser-test"), "{error}");
    assert_eq!(git.history(&format!("work/{sid}")).len(), 1);
}

#[actix_web::test]
async fn the_agents_checkpoint_is_recorded_only_at_the_branch_head() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let (workspace, sid) = session(&pool, "apps-org/butik-1a2b3c4d").await;
    let branch = format!("work/{sid}");
    let git = web::Data::new(Git::with_branch(&branch));
    let head = git.history(&branch)[0].clone();
    let handler = handler(&pool, github(git.clone()));
    let queue = MemoryQueue::default();
    let report = |commit: String| {
        let pool = pool.clone();
        let workspace = workspace.clone();
        let sid = sid.clone();
        async move {
            shipsure_db::model::report_checkpoint(
                &pool,
                &workspace,
                &sid,
                shipsure_db::model::ReportedCheckpoint {
                    commit_sha: &commit,
                    summary: "La till en knapp",
                    technical_summary: "Added a button to the start page.",
                },
            )
            .await
            .expect("report")
        }
    };
    let scope = tenancy::Scope {
        user: None,
        workspace: Some(workspace.clone()),
    };

    // A commit that is not on the branch is not recorded.
    assert!(report("f".repeat(40)).await);
    relay_once(&pool, &queue).await.expect("relay");
    consume_once(&pool, &queue, &handler, Duration::ZERO)
        .await
        .expect("consume");
    let listed = chat::list_checkpoints(&pool, &scope, &sid, None, 100)
        .await
        .expect("list")
        .expect("session");
    assert!(listed.is_empty());

    // The branch head is, once, with both summaries.
    for _ in 0..2 {
        assert!(report(head.clone()).await);
        relay_once(&pool, &queue).await.expect("relay");
        consume_once(&pool, &queue, &handler, Duration::ZERO)
            .await
            .expect("consume");
    }
    let listed = chat::list_checkpoints(&pool, &scope, &sid, None, 100)
        .await
        .expect("list")
        .expect("session");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].summary, "La till en knapp");
    let technical = shipsure_db::sqlx::query_scalar::<_, Option<String>>(
        "SELECT technical_summary FROM checkpoints",
    )
    .fetch_one(&pool)
    .await
    .expect("technical");
    assert_eq!(
        technical.as_deref(),
        Some("Added a button to the start page.")
    );

    // An ended session reports nothing more.
    shipsure_db::builder::end_session(&pool, &workspace, &sid, "stopped", "idle")
        .await
        .expect("end");
    assert!(!report(head).await);
}

#[actix_web::test]
async fn git_tokens_go_only_to_an_active_sessions_credential() {
    use actix_web::test;
    use shipsure_domain::model::ModelKeys;
    use shipsure_worker::git_tokens::{self, GitTokens};

    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let (workspace, sid) = session(&pool, "apps-org/butik-1a2b3c4d").await;
    let git = web::Data::new(Git::with_branch(&format!("work/{sid}")));
    let keys = std::sync::Arc::new(ModelKeys::new(&[3u8; 32]).expect("key"));
    // As the application role, as in production.
    let app_pool = app_pool(&db, &pool).await;
    let tokens = web::Data::new(GitTokens::new(
        keys.clone(),
        Some(std::sync::Arc::new(github(git))),
        app_pool,
    ));
    let app = test::init_service(
        App::new()
            .app_data(tokens)
            .route("/internal/git-token", web::post().to(git_tokens::route)),
    )
    .await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let ask = |bearer: Option<String>| {
        let mut req = test::TestRequest::post().uri("/internal/git-token");
        if let Some(b) = bearer {
            req = req.insert_header(("authorization", format!("Bearer {b}")));
        }
        req.to_request()
    };
    let good = keys
        .issue(sid.as_str(), workspace.as_str(), now)
        .expect("issue");
    let res = test::call_service(&app, ask(Some(good.clone()))).await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let body: Value = test::read_body_json(res).await;
    assert_eq!(body["token"], "ghs_test");
    assert_eq!(body["use_for_seconds"], 3000);

    // No credential, another key's, or one pairing the session with another
    // workspace: refused.
    let other = ModelKeys::new(&[4u8; 32])
        .expect("key")
        .issue(sid.as_str(), workspace.as_str(), now)
        .expect("issue");
    let crossed = keys
        .issue(sid.as_str(), "ws_01jq0000000000000000000000", now)
        .expect("issue");
    for bad in [
        None,
        Some(other),
        Some(crossed),
        Some("v1.model.x".to_owned()),
    ] {
        let res = test::call_service(&app, ask(bad.clone())).await;
        assert_eq!(res.status(), 401, "{bad:?}");
    }
    // A stopped session's credential is refused at once.
    shipsure_db::builder::end_session(&pool, &workspace, &sid, "stopped", "idle")
        .await
        .expect("end");
    let res = test::call_service(&app, ask(Some(good))).await;
    assert_eq!(res.status(), 401);
}
