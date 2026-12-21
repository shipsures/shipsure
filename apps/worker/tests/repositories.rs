//! The repository job end to end (M1.5): a project's outbox message is
//! relayed and handled; the worker creates the repository from the
//! templates against a local stand-in for GitHub, protects it and marks the
//! project ready. Repeating the job changes nothing; without the App key
//! the job stays queued.

use std::{net::TcpListener, path::Path, sync::Mutex, time::Duration};

use actix_web::{App, HttpRequest, HttpResponse, HttpServer, web};
use aws_lc_rs::{
    encoding::AsDer,
    rsa::{KeyPair, KeySize},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use shipsure_db::{PgPool, PoolConfig, lazy_pool, migrate, tenancy, testing::TestDatabase};
use shipsure_github::{AppCredentials, GitHub, PEM_BEGIN, PEM_END};
use shipsure_providers::queue::memory::MemoryQueue;
use shipsure_worker::{
    PlatformHandler, consume_once, relay_once, repositories::Repositories, templates::Templates,
};

#[cfg(test)]
fn pkcs1(der: &[u8]) -> Vec<u8> {
    fn header(d: &[u8]) -> (u8, usize, usize) {
        if d[1] < 0x80 {
            (d[0], 2, usize::from(d[1]))
        } else {
            let n = usize::from(d[1] & 0x7f);
            (
                d[0],
                2 + n,
                d[2..2 + n]
                    .iter()
                    .fold(0usize, |a, b| (a << 8) | usize::from(*b)),
            )
        }
    }
    let (_, h, _) = header(der);
    let mut rest = &der[h..];
    for _ in 0..2 {
        let (_, h, len) = header(rest);
        rest = &rest[h + len..];
    }
    let (_, h, len) = header(rest);
    rest[h..h + len].to_vec()
}

#[cfg(test)]
fn credentials() -> AppCredentials {
    let pair = KeyPair::generate(KeySize::Rsa2048).expect("key");
    let pem = format!(
        "{PEM_BEGIN}\n{}\n{PEM_END}\n",
        STANDARD.encode(pkcs1(pair.as_der().expect("der").as_ref()))
    );
    AppCredentials::from_secret(
        &json!({ "app_id": 1, "installation_id": 7, "private_key": pem }).to_string(),
    )
    .expect("credentials")
}

#[cfg(test)]
#[derive(Default)]
struct Fake {
    repos: Mutex<Vec<String>>,
    rulesets: Mutex<Vec<String>>,
    commits: Mutex<u32>,
    files: Mutex<Vec<(String, Vec<u8>)>>,
    blobs: Mutex<Vec<Vec<u8>>>,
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
async fn pool(db: &TestDatabase) -> PgPool {
    let pool = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Url(db.url.clone()),
        root_cert: None,
        max_connections: 4,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
    })
    .expect("pool");
    migrate(&pool).await.expect("migrate");
    pool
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
    };
    let consumed = consume_once(&pool, &queue, &unconfigured, Duration::ZERO)
        .await
        .expect("consume");
    assert_eq!(consumed.failed, 1);

    let fake = web::Data::new(Fake::default());
    let handler = PlatformHandler {
        pool: pool.clone(),
        repositories: Repositories::new(Some(github(fake.clone())), templates()),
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
