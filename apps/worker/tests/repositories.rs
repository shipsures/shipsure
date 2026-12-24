//! The repository job end to end (M1.5): a project's outbox message is
//! relayed and handled; the worker creates the repository from the
//! templates against a local stand-in for GitHub, protects it and marks the
//! project ready. Repeating the job changes nothing; without the App key
//! the job stays queued.

use std::{net::TcpListener, path::Path, sync::Mutex, time::Duration};

use actix_web::{App, HttpRequest, HttpResponse, HttpServer, web};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use shipsure_db::{PgPool, tenancy, testing::TestDatabase};
use shipsure_github::GitHub;
use shipsure_providers::queue::memory::MemoryQueue;
use shipsure_worker::{
    PlatformHandler, consume_once, relay_once, repositories::Repositories, templates::Templates,
};

#[cfg(test)]
mod common;
#[cfg(test)]
use common::{credentials, pool};

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
#[derive(Default)]
struct Fake {
    repos: Mutex<Vec<String>>,
    rulesets: Mutex<Vec<String>>,
    commits: Mutex<u32>,
    files: Mutex<Vec<(String, Vec<u8>)>>,
    blobs: Mutex<Vec<Vec<u8>>>,
    branches: Mutex<Vec<String>>,
    topics: Mutex<Vec<Value>>,
}

#[cfg(test)]
async fn handle(fake: web::Data<Fake>, req: HttpRequest, body: web::Bytes) -> HttpResponse {
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let path = req.path().to_owned();
    let parts: Vec<&str> = path.split('/').collect();
    match (req.method().as_str(), parts.as_slice()) {
        ("POST", ["", "app", "installations", "7", "access_tokens"]) => {
            HttpResponse::Created().json(json!({ "token": "ghs_test" }))
        }
        ("POST", ["", "orgs", "apps-org", "repos"]) => {
            let mut repos = fake.repos.lock().expect("lock");
            let name = json["name"].as_str().unwrap_or_default().to_owned();
            if repos.contains(&name) {
                return HttpResponse::UnprocessableEntity().finish();
            }
            repos.push(name);
            HttpResponse::Created().json(json!({}))
        }
        ("GET", ["", "repos", "apps-org", _, "git", "ref", "heads", "main"]) => {
            HttpResponse::Ok().json(json!({ "object": { "sha": "c0" } }))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "blobs"]) => {
            let mut blobs = fake.blobs.lock().expect("lock");
            blobs.push(
                STANDARD
                    .decode(json["content"].as_str().unwrap_or_default())
                    .unwrap_or_default(),
            );
            HttpResponse::Created().json(json!({ "sha": format!("b{}", blobs.len() - 1) }))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "trees"]) => {
            let blobs = fake.blobs.lock().expect("lock");
            let mut files = fake.files.lock().expect("lock");
            for entry in json["tree"].as_array().into_iter().flatten() {
                let index: usize = entry["sha"].as_str().unwrap_or("b0")[1..]
                    .parse()
                    .unwrap_or(0);
                files.push((
                    entry["path"].as_str().unwrap_or_default().to_owned(),
                    blobs[index].clone(),
                ));
            }
            HttpResponse::Created().json(json!({ "sha": "t1" }))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "commits"]) => {
            *fake.commits.lock().expect("lock") += 1;
            HttpResponse::Created().json(json!({ "sha": "c1" }))
        }
        ("PATCH", ["", "repos", "apps-org", _, "git", "refs", "heads", "main"]) => {
            HttpResponse::Ok().json(json!({}))
        }
        ("POST", ["", "repos", "apps-org", _, "git", "refs"]) => {
            fake.branches
                .lock()
                .expect("lock")
                .push(json["ref"].as_str().unwrap_or_default().to_owned());
            HttpResponse::Created().json(json!({}))
        }
        ("PUT", ["", "repos", "apps-org", _, "topics"]) => {
            fake.topics
                .lock()
                .expect("lock")
                .push(json["names"].clone());
            HttpResponse::Ok().json(json!({}))
        }
        ("GET", ["", "repos", "apps-org", _, "rulesets"]) => {
            let names: Vec<Value> = fake
                .rulesets
                .lock()
                .expect("lock")
                .iter()
                .map(|n| json!({ "name": n }))
                .collect();
            HttpResponse::Ok().json(names)
        }
        ("POST", ["", "repos", "apps-org", _, "rulesets"]) => {
            fake.rulesets
                .lock()
                .expect("lock")
                .push(json["name"].as_str().unwrap_or_default().to_owned());
            HttpResponse::Created().json(json!({}))
        }
        _ => HttpResponse::NotFound().finish(),
    }
}

#[cfg(test)]
fn github(fake: web::Data<Fake>) -> GitHub {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let server = HttpServer::new(move || {
        App::new()
            .app_data(fake.clone())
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
fn templates() -> Templates {
    Templates::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates"))
        .expect("templates")
}

#[actix_web::test]
async fn a_new_project_gets_a_protected_repository_from_the_templates() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let user = tenancy::ensure_user(&pool, "sub-1", &format!("ada{}example.test", '@'))
        .await
        .expect("user");
    let workspace = tenancy::create_workspace(&pool, &user, "A")
        .await
        .expect("workspace");
    let project = tenancy::create_project_with(
        &pool,
        &user,
        &workspace,
        &tenancy::NewProject {
            name: "Bokningar".to_owned(),
            slug: "bokningar".to_owned(),
            backend: "rust-actix".to_owned(),
            web_kind: "server".to_owned(),
        },
        &json!({ "template_commit": "b".repeat(40) }),
    )
    .await
    .expect("project");

    // Without the App key the job fails and stays queued.
    let queue = MemoryQueue::default();
    relay_once(&pool, &queue).await.expect("relay");
    let unconfigured = PlatformHandler {
        pool: pool.clone(),
        repositories: Repositories::new(None, templates()),
        sessions: None,
    };
    let consumed = consume_once(&pool, &queue, &unconfigured, Duration::ZERO)
        .await
        .expect("consume");
    assert_eq!(consumed.failed, 1);

    let fake = web::Data::new(Fake::default());
    let handler = PlatformHandler {
        pool: pool.clone(),
        repositories: Repositories::new(Some(github(fake.clone())), templates()),
        sessions: None,
    };
    queue.expire_visibility();
    let consumed = consume_once(&pool, &queue, &handler, Duration::ZERO)
        .await
        .expect("consume");
    assert_eq!(consumed.handled, 1);

    let suffix: String = project
        .as_str()
        .chars()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let name = format!("bokningar-{suffix}");
    assert_eq!(
        fake.repos.lock().expect("lock").as_slice(),
        std::slice::from_ref(&name)
    );
    assert_eq!(
        *fake.rulesets.lock().expect("lock"),
        ["platform: main", "platform: work branches"]
    );
    let files = fake.files.lock().expect("lock").clone();
    let text = |path: &str| {
        files
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    };
    assert!(text("platform.yaml").contains("app: bokningar\n"));
    assert!(text("platform.yaml").contains("  kind: server\n"));
    assert!(text("backend/Cargo.toml").contains(&format!("rev = \"{}\"", "b".repeat(40))));
    assert!(files.iter().any(|(p, _)| p == "frontend/lib/session.ts"));

    let (repository, status): (Option<String>, String) = shipsure_db::sqlx::query_as(
        "SELECT repository, repository_status FROM projects WHERE id = $1",
    )
    .bind(project.as_str())
    .fetch_one(&pool)
    .await
    .expect("project");
    assert_eq!(
        (repository, status),
        (Some(format!("apps-org/{name}")), "ready".to_owned())
    );

    // Repeating the job (a redelivery after a lost acknowledgement) makes no
    // new commit and no new ruleset.
    let payload = json!({
        "workspace_id": workspace.as_str(), "project_id": project.as_str(), "name": "Bokningar",
        "slug": "bokningar", "web_kind": "server", "template_commit": "b".repeat(40),
    });
    handler
        .repositories
        .handle(&pool, &payload)
        .await
        .expect("again");
    assert_eq!(*fake.commits.lock().expect("lock"), 1);
    assert_eq!(fake.rulesets.lock().expect("lock").len(), 2);
    assert!(
        handler
            .repositories
            .handle(&pool, &json!({ "slug": "x" }))
            .await
            .is_err(),
        "malformed job"
    );
}

/// A sandbox runtime that records what it was asked and answers with a
/// state the test sets.
#[cfg(test)]
#[derive(Default)]
struct FakeSandboxes {
    started: Mutex<Vec<shipsure_providers::SandboxSpec>>,
    stopped: Mutex<Vec<(String, String)>>,
    state: Mutex<Option<shipsure_providers::SandboxState>>,
}

#[cfg(test)]
impl shipsure_providers::Sandboxes for FakeSandboxes {
    async fn create_sandbox(
        &self,
        spec: &shipsure_providers::SandboxSpec,
    ) -> Result<String, shipsure_providers::SandboxError> {
        let mut started = self.started.lock().expect("lock");
        started.push(spec.clone());
        Ok(format!("arn:task/{}", started.len()))
    }
    async fn sandbox_status(
        &self,
        _: &str,
    ) -> Result<shipsure_providers::SandboxState, shipsure_providers::SandboxError> {
        Ok(self
            .state
            .lock()
            .expect("lock")
            .unwrap_or(shipsure_providers::SandboxState::Starting))
    }
    async fn stop_sandbox(
        &self,
        reference: &str,
        reason: &str,
    ) -> Result<(), shipsure_providers::SandboxError> {
        self.stopped
            .lock()
            .expect("lock")
            .push((reference.to_owned(), reason.to_owned()));
        Ok(())
    }
    async fn find_sandbox(
        &self,
        _: &str,
    ) -> Result<Option<shipsure_providers::SandboxAddress>, shipsure_providers::SandboxError> {
        Ok(None)
    }
}

#[cfg(test)]
fn started(outcome: shipsure_db::builder::StartOutcome) -> shipsure_db::builder::SessionView {
    match outcome {
        shipsure_db::builder::StartOutcome::Started(s) => Some(s),
        _ => None,
    }
    .expect("expected a start")
}

#[cfg(test)]
async fn session_state(pool: &PgPool, id: &str) -> (String, Option<String>, Option<String>) {
    shipsure_db::sqlx::query_as(
        "SELECT state, sandbox, stop_reason FROM builder_sessions WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .expect("session")
}

/// Builder sandboxes (M1.6): a start creates the work branch, gives the
/// sandbox a token for the repository and the branch, and records it;
/// redelivery starts nothing twice; the reaper marks it running, stops it
/// when idle, fails it when it vanishes or never starts; a stop request
/// stops it.
#[actix_web::test]
async fn sandboxes_start_run_idle_stop_and_fail() {
    use shipsure_db::builder;
    use shipsure_worker::sessions::Sessions;
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let user = tenancy::ensure_user(&pool, "sub-1", &format!("ada{}example.test", '@'))
        .await
        .expect("user");
    let workspace = tenancy::create_workspace(&pool, &user, "A")
        .await
        .expect("workspace");
    let project = tenancy::create_project(
        &pool,
        &user,
        &workspace,
        &tenancy::NewProject {
            name: "Butik".into(),
            slug: "butik".into(),
            backend: "rust-actix".into(),
            web_kind: "static".into(),
        },
    )
    .await
    .expect("project");
    tenancy::set_repository(
        &pool,
        &workspace,
        &project,
        Some("apps-org/butik-12345678"),
        "ready",
    )
    .await
    .expect("ready");
    // The repository job queued with the project is not under test here.
    shipsure_db::sqlx::query("DELETE FROM outbox")
        .execute(&pool)
        .await
        .expect("clear");

    let fake = web::Data::new(Fake::default());
    let sandboxes = std::sync::Arc::new(FakeSandboxes::default());
    let model_keys =
        std::sync::Arc::new(shipsure_domain::model::ModelKeys::new(&[5u8; 32]).expect("model key"));
    let sessions = Sessions::new(
        sandboxes.clone(),
        Some(std::sync::Arc::new(github(fake.clone()))),
        model_keys.clone(),
    );
    let handler = PlatformHandler {
        pool: pool.clone(),
        repositories: Repositories::new(None, templates()),
        sessions: Some(sessions.clone()),
    };
    let queue = MemoryQueue::default();
    let start = |limit| builder::start_session(&pool, &user, &workspace, &project, limit);

    let first = started(start(1).await.expect("start"));
    relay_once(&pool, &queue).await.expect("relay");
    assert_eq!(
        consume_once(&pool, &queue, &handler, Duration::ZERO)
            .await
            .expect("consume")
            .handled,
        1
    );
    let spec = sandboxes.started.lock().expect("lock")[0].clone();
    assert_eq!(spec.session_id, first.id.as_str());
    assert_eq!(spec.repository, "apps-org/butik-12345678");
    assert_eq!(spec.branch, format!("work/{}", first.id.as_str()));
    // The sandbox gets the session's model-proxy credential, not a GitHub
    // token (decision 0045 §3).
    let grant = model_keys
        .verify(&spec.model_token, now_secs())
        .expect("a valid credential");
    assert_eq!(grant.session, first.id.as_str());
    assert_eq!(grant.workspace, workspace.as_str());
    assert_eq!(spec.web_kind, "static");
    assert_eq!(
        *fake.branches.lock().expect("lock"),
        [format!("refs/heads/work/{}", first.id.as_str())]
    );
    assert_eq!(
        session_state(&pool, first.id.as_str()).await,
        ("starting".into(), Some("arn:task/1".into()), None)
    );

    // A redelivered start starts nothing new.
    let payload = json!({ "workspace_id": workspace.as_str(), "session_id": first.id.as_str() });
    sessions.start(&pool, &payload).await.expect("again");
    assert_eq!(sandboxes.started.lock().expect("lock").len(), 1);

    // Running, then idle for longer than the limit: stopped.
    *sandboxes.state.lock().expect("lock") = Some(shipsure_providers::SandboxState::Running);
    assert_eq!(sessions.reap(&pool).await.expect("reap"), 0);
    assert_eq!(session_state(&pool, first.id.as_str()).await.0, "running");
    shipsure_db::sqlx::query(
        "UPDATE builder_sessions SET last_seen_at = now() - interval '16 minutes'",
    )
    .execute(&pool)
    .await
    .expect("idle");
    assert_eq!(sessions.reap(&pool).await.expect("reap"), 1);
    assert_eq!(
        session_state(&pool, first.id.as_str()).await,
        (
            "stopped".into(),
            Some("arn:task/1".into()),
            Some("idle".into())
        )
    );
    assert_eq!(
        sandboxes.stopped.lock().expect("lock").as_slice(),
        [("arn:task/1".to_owned(), "idle".to_owned())]
    );

    // A sandbox that vanishes fails its session.
    let second = started(start(1).await.expect("start"));
    sessions
        .start(
            &pool,
            &json!({ "workspace_id": workspace.as_str(), "session_id": second.id.as_str() }),
        )
        .await
        .expect("start");
    *sandboxes.state.lock().expect("lock") = Some(shipsure_providers::SandboxState::Stopped);
    assert_eq!(sessions.reap(&pool).await.expect("reap"), 1);
    assert_eq!(
        session_state(&pool, second.id.as_str()).await.2.as_deref(),
        Some("sandbox-stopped")
    );

    // A stop request stops the sandbox through the queue.
    *sandboxes.state.lock().expect("lock") = Some(shipsure_providers::SandboxState::Running);
    let third = started(start(1).await.expect("start"));
    shipsure_db::sqlx::query("DELETE FROM outbox")
        .execute(&pool)
        .await
        .expect("clear");
    sessions
        .start(
            &pool,
            &json!({ "workspace_id": workspace.as_str(), "session_id": third.id.as_str() }),
        )
        .await
        .expect("start");
    assert!(
        builder::request_stop(&pool, &user, &workspace, &third.id)
            .await
            .expect("stop")
    );
    relay_once(&pool, &queue).await.expect("relay");
    assert_eq!(
        consume_once(&pool, &queue, &handler, Duration::ZERO)
            .await
            .expect("consume")
            .handled,
        1
    );
    assert_eq!(
        session_state(&pool, third.id.as_str()).await,
        (
            "stopped".into(),
            Some("arn:task/3".into()),
            Some("stopped-by-user".into())
        )
    );

    // A session whose sandbox never started fails after the start limit.
    let fourth = started(start(1).await.expect("start"));
    shipsure_db::sqlx::query(
        "UPDATE builder_sessions SET created_at = now() - interval '16 minutes' WHERE id = $1",
    )
    .bind(fourth.id.as_str())
    .execute(&pool)
    .await
    .expect("old");
    assert_eq!(sessions.reap(&pool).await.expect("reap"), 1);
    assert_eq!(
        session_state(&pool, fourth.id.as_str()).await,
        ("failed".into(), None, Some("start-timeout".into()))
    );

    // Without the App key a start waits for a retry.
    let no_app = Sessions::new(sandboxes.clone(), None, model_keys.clone());
    let fifth = started(start(1).await.expect("start"));
    assert!(
        no_app
            .start(
                &pool,
                &json!({ "workspace_id": workspace.as_str(), "session_id": fifth.id.as_str() })
            )
            .await
            .is_err()
    );
}

/// Repositories an environment creates carry its topic (decision 0041 §6).
#[actix_web::test]
async fn repositories_are_tagged_with_the_environment() {
    let db = TestDatabase::start().expect("db");
    let pool = pool(&db).await;
    let user = tenancy::ensure_user(&pool, "sub-1", &format!("ada{}example.test", '@'))
        .await
        .expect("user");
    let workspace = tenancy::create_workspace(&pool, &user, "A")
        .await
        .expect("workspace");
    tenancy::create_project(
        &pool,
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
    let fake = web::Data::new(Fake::default());
    let handler = PlatformHandler {
        pool: pool.clone(),
        repositories: Repositories::new(Some(github(fake.clone())), templates()).tagged("staging"),
        sessions: None,
    };
    let queue = MemoryQueue::default();
    relay_once(&pool, &queue).await.expect("relay");
    assert_eq!(
        consume_once(&pool, &queue, &handler, Duration::ZERO)
            .await
            .expect("consume")
            .handled,
        1
    );
    assert_eq!(
        *fake.topics.lock().expect("lock"),
        [json!(["shipsure-staging"])]
    );
}
