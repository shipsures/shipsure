//! The model proxy against real PostgreSQL as the application role, with a
//! fake model (decision 0045; TM-006, TM-015, TM-025): every route needs a
//! valid credential of an active session on the proxy's own host; keys are
//! removed before the model sees them; output is capped; usage is metered
//! and the budgets refuse calls; one session never reaches another's chat.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use actix_web::{App, HttpResponse, HttpServer, test, web};
use futures_util::stream;
use serde_json::{Value, json};
use shipsure_db::{
    Connect, PgPool, PoolConfig,
    builder::{self, StartOutcome},
    lazy_pool, migrate,
    model::{self as db, ModelUsage},
    set_app_role_password,
    tenancy::{self, NewProject},
    testing::TestDatabase,
};
use shipsure_domain::{
    ids::{BuilderSessionId, WorkspaceId},
    model::ModelKeys,
    secrets::REDACTED,
};
use shipsure_model_proxy::{
    Proxy, Settings,
    budget::{Budgets, Price},
    configure,
    converse::RequestLimits,
};
use shipsure_providers::{ModelError, ModelReply, ModelStream, Models, StreamChunk, TokenUsage};
use shipsure_telemetry::metrics::{ModelProxyMetrics, meter};

const PASSWORD: &str = "model-proxy-test-password";
const HOST: &str = "models.example.test";
const MODEL: &str = "qwen.qwen3-coder-480b-a35b-v1:0";
const KEY: &[u8] = &[7u8; 32];

fn test_email(local: &str) -> String {
    format!("{local}{}example.test", '@')
}

fn aws_key() -> String {
    format!("{}{}", "AKIA", "ZXCVBNMASDFGHJKL")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// What the fake model answers, and what it was sent.
#[derive(Clone, Default)]
struct FakeModel {
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    usage: Option<TokenUsage>,
    status: u16,
}

impl Models for FakeModel {
    async fn converse(&self, model: &str, body: Vec<u8>) -> Result<ModelReply, ModelError> {
        self.calls
            .lock()
            .unwrap()
            .push((model.to_owned(), serde_json::from_slice(&body).unwrap()));
        Ok(ModelReply {
            status: self.status,
            content_type: "application/json".into(),
            body: br#"{"output":{"message":{"role":"assistant","content":[{"text":"Klart"}]}}}"#
                .to_vec(),
            usage: self.usage,
        })
    }

    async fn converse_stream(&self, model: &str, body: Vec<u8>) -> Result<ModelStream, ModelError> {
        self.calls
            .lock()
            .unwrap()
            .push((model.to_owned(), serde_json::from_slice(&body).unwrap()));
        let mut chunks = vec![Ok(StreamChunk {
            bytes: b"event-one".to_vec(),
            usage: None,
        })];
        if self.usage.is_some() {
            chunks.push(Ok(StreamChunk {
                bytes: b"event-metadata".to_vec(),
                usage: self.usage,
            }));
        }
        Ok(ModelStream {
            status: self.status,
            content_type: "application/vnd.amazon.eventstream".into(),
            chunks: Box::pin(stream::iter(chunks)),
        })
    }
}

async fn pools(db: &TestDatabase) -> PgPool {
    let base = PoolConfig {
        connect: Connect::Url(db.url.clone()),
        max_connections: 4,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
        root_cert: None,
    };
    let admin = lazy_pool(&base).unwrap();
    migrate(&admin).await.unwrap();
    set_app_role_password(&admin, PASSWORD).await.unwrap();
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
    .unwrap()
}

/// A tester with a running session; returns its ids.
async fn session(app: &PgPool, who: &str) -> (WorkspaceId, BuilderSessionId) {
    let user = tenancy::ensure_user(app, &format!("sub-{who}"), &test_email(who))
        .await
        .unwrap();
    let ws = tenancy::create_workspace(app, &user, &format!("{who} AB"))
        .await
        .unwrap();
    let project = tenancy::create_project(
        app,
        &user,
        &ws,
        &NewProject {
            name: format!("Projekt {who}"),
            slug: format!("p-{who}"),
            backend: "rust-actix".into(),
            web_kind: "static".into(),
        },
    )
    .await
    .unwrap();
    tenancy::set_repository(app, &ws, &project, Some(&format!("org/p-{who}")), "ready")
        .await
        .unwrap();
    let outcome = builder::start_session(app, &user, &ws, &project, 1)
        .await
        .unwrap();
    let s = match outcome {
        StartOutcome::Started(s) => Some(s),
        _ => None,
    }
    .expect("a session");
    (ws, s.id)
}

fn token(ws: &WorkspaceId, ses: &BuilderSessionId) -> String {
    ModelKeys::new(KEY)
        .unwrap()
        .issue(ses.as_str(), ws.as_str(), now())
        .unwrap()
}

fn settings(worker: &str) -> Settings {
    Settings {
        host: HOST.into(),
        model_id: MODEL.into(),
        price: Price {
            input: 450_000,
            output: 1_800_000,
        },
        budgets: Budgets {
            session: 1_000_000,
            workspace: 2_000_000,
            platform: 5_000_000,
        },
        limits: RequestLimits {
            max_text_bytes: 400 * 1024,
            max_output_tokens: 4096,
        },
        worker_git_token_url: worker.into(),
    }
}

fn proxy(db: PgPool, model: FakeModel, worker: &str) -> web::Data<Proxy<FakeModel>> {
    web::Data::new(Proxy {
        settings: settings(worker),
        keys: ModelKeys::new(KEY).unwrap(),
        db,
        models: model,
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
        metrics: ModelProxyMetrics::new(&meter()),
    })
}

fn post(path: &str, bearer: Option<&str>, body: &Value) -> test::TestRequest {
    let mut req = test::TestRequest::post()
        .uri(path)
        .insert_header(("host", HOST))
        .set_json(body);
    if let Some(t) = bearer {
        req = req.insert_header(("authorization", format!("Bearer {t}")));
    }
    req
}

fn converse_body(text: &str) -> Value {
    json!({
        "messages": [{"role": "user", "content": [{"text": text}]}],
        "inferenceConfig": {"maxTokens": 100_000}
    })
}

async fn spent(app: &PgPool, ws: &WorkspaceId, ses: &BuilderSessionId) -> i64 {
    db::spend(app, ws, ses, "2000-01-01T00:00:00Z")
        .await
        .unwrap()
        .session
}

#[actix_web::test]
async fn every_route_needs_an_active_sessions_credential_on_the_right_host() {
    let database = TestDatabase::start().expect("database");
    let app_pool = pools(&database).await;
    let (ws, ses) = session(&app_pool, "alice").await;
    let model = FakeModel {
        status: 200,
        usage: Some(TokenUsage {
            input: 10,
            output: 2,
        }),
        ..FakeModel::default()
    };
    let app = test::init_service(
        App::new()
            .app_data(proxy(
                app_pool.clone(),
                model.clone(),
                "http://127.0.0.1:9/",
            ))
            .configure(configure::<FakeModel>),
    )
    .await;
    let good = token(&ws, &ses);
    let other_key = ModelKeys::new(&[8u8; 32])
        .unwrap()
        .issue(ses.as_str(), ws.as_str(), now())
        .unwrap();
    let expired = ModelKeys::new(KEY)
        .unwrap()
        .issue(ses.as_str(), ws.as_str(), now() - 20_000)
        .unwrap();
    let routes = [
        "/v1/bedrock/model/agent/converse",
        "/v1/bedrock/model/agent/converse-stream",
        "/v1/session/messages",
        "/v1/session/checkpoints",
        "/v1/session/activity",
        "/v1/session/git-token",
    ];
    for route in routes {
        for bad in [
            None,
            Some("v1.model.x"),
            Some(other_key.as_str()),
            Some(expired.as_str()),
        ] {
            let res = test::call_service(&app, post(route, bad, &json!({})).to_request()).await;
            assert_eq!(res.status(), 401, "{route} {bad:?}");
        }
        // The right credential on another host is refused too.
        let res = test::call_service(
            &app,
            post(route, Some(&good), &json!({}))
                .insert_header(("host", "evil.example.test"))
                .to_request(),
        )
        .await;
        assert_eq!(res.status(), 421, "{route}");
    }
    let res = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/session/messages")
            .insert_header(("host", HOST))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), 401);

    // Works while the session runs...
    let res = test::call_service(
        &app,
        post(
            "/v1/bedrock/model/agent/converse",
            Some(&good),
            &converse_body("Hej"),
        )
        .to_request(),
    )
    .await;
    assert_eq!(res.status(), 200);
    // The activity takes only a fixed kind (decision 0052).
    for (body, status) in [
        (json!({"kind": "reading"}), 204),
        (json!({"kind": "dancing"}), 400),
        (json!({"kind": "<script>"}), 400),
        (json!({}), 400),
    ] {
        let res = test::call_service(
            &app,
            post("/v1/session/activity", Some(&good), &body).to_request(),
        )
        .await;
        assert_eq!(res.status(), status, "{body}");
    }
    // ...and not a moment after it stopped, although the credential has
    // not expired.
    builder::end_session(&app_pool, &ws, &ses, "stopped", "idle")
        .await
        .unwrap();
    for route in routes {
        let res = test::call_service(&app, post(route, Some(&good), &json!({})).to_request()).await;
        assert_eq!(res.status(), 401, "{route} after stop");
    }
    assert_eq!(model.calls.lock().unwrap().len(), 1);
    // Health checks need nothing.
    let res = test::call_service(&app, test::TestRequest::get().uri("/healthz").to_request()).await;
    assert_eq!(res.status(), 200);
}

#[actix_web::test]
async fn keys_never_reach_the_model_output_is_capped_and_usage_is_metered() {
    let database = TestDatabase::start().expect("database");
    let app_pool = pools(&database).await;
    let (ws, ses) = session(&app_pool, "alice").await;
    let model = FakeModel {
        status: 200,
        usage: Some(TokenUsage {
            input: 20_000,
            output: 1_000,
        }),
        ..FakeModel::default()
    };
    let app = test::init_service(
        App::new()
            .app_data(proxy(
                app_pool.clone(),
                model.clone(),
                "http://127.0.0.1:9/",
            ))
            .configure(configure::<FakeModel>),
    )
    .await;
    let t = token(&ws, &ses);
    let body = converse_body(&format!("Filen innehåller AWS_KEY={}", aws_key()));
    let res = test::call_service(
        &app,
        post("/v1/bedrock/model/agent/converse", Some(&t), &body).to_request(),
    )
    .await;
    assert_eq!(res.status(), 200);
    let reply: Value = test::read_body_json(res).await;
    assert_eq!(reply["output"]["message"]["content"][0]["text"], "Klart");
    {
        let calls = model.calls.lock().unwrap();
        let (model_id, sent) = &calls[0];
        assert_eq!(model_id, MODEL);
        let text = sent["messages"][0]["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains(&aws_key()));
        assert!(text.contains(REDACTED));
        assert_eq!(sent["inferenceConfig"]["maxTokens"], 4096);
    }
    // 20,000 × 0.45 + 1,000 × 1.80 micro-dollars per token.
    assert_eq!(spent(&app_pool, &ws, &ses).await, 10_800);

    // Streams pass the events through and meter the usage they report.
    let res = test::call_service(
        &app,
        post(
            "/v1/bedrock/model/agent/converse-stream",
            Some(&t),
            &converse_body("Mer"),
        )
        .to_request(),
    )
    .await;
    assert_eq!(res.status(), 200);
    let bytes = test::read_body(res).await;
    assert_eq!(&bytes[..], b"event-oneevent-metadata");
    assert_eq!(spent(&app_pool, &ws, &ses).await, 21_600);

    // Only the alias exists; refused requests never reach the model.
    let before = model.calls.lock().unwrap().len();
    for (path, body, status) in [
        (
            "/v1/bedrock/model/anthropic.claude/converse",
            converse_body("x"),
            404,
        ),
        (
            "/v1/bedrock/model/agent/converse",
            json!({"messages": [], "guardrailConfig": {}}),
            400,
        ),
        (
            "/v1/bedrock/model/agent/converse",
            json!({"messages": [{"role": "user", "content": [{"image": {}}]}]}),
            400,
        ),
        (
            "/v1/bedrock/model/agent/converse",
            converse_body(&"a".repeat(400 * 1024 + 1)),
            413,
        ),
    ] {
        let res = test::call_service(&app, post(path, Some(&t), &body).to_request()).await;
        assert_eq!(res.status(), status, "{path}");
    }
    assert_eq!(model.calls.lock().unwrap().len(), before);
}

#[actix_web::test]
async fn an_answer_without_usage_is_metered_at_its_worst_case() {
    let database = TestDatabase::start().expect("database");
    let app_pool = pools(&database).await;
    let (ws, ses) = session(&app_pool, "alice").await;
    let model = FakeModel {
        status: 200,
        usage: None,
        ..FakeModel::default()
    };
    let app = test::init_service(
        App::new()
            .app_data(proxy(app_pool.clone(), model, "http://127.0.0.1:9/"))
            .configure(configure::<FakeModel>),
    )
    .await;
    let t = token(&ws, &ses);
    let res = test::call_service(
        &app,
        post(
            "/v1/bedrock/model/agent/converse-stream",
            Some(&t),
            &converse_body("abc"),
        )
        .to_request(),
    )
    .await;
    assert_eq!(res.status(), 200);
    drop(test::read_body(res).await);
    // The worst case: 3 input tokens (7 bytes of text) and 4,096 output tokens,
    // recorded by a task once the stream is gone.
    let mut tries = 0;
    while spent(&app_pool, &ws, &ses).await == 0 && tries < 50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        tries += 1;
    }
    assert_eq!(spent(&app_pool, &ws, &ses).await, 2 + 7_373);
}

#[actix_web::test]
async fn budgets_refuse_calls_before_they_reach_the_model() {
    let database = TestDatabase::start().expect("database");
    let app_pool = pools(&database).await;
    let (wa, sa) = session(&app_pool, "alice").await;
    let (wb, sb) = session(&app_pool, "bob").await;
    let model = FakeModel {
        status: 200,
        usage: Some(TokenUsage {
            input: 1,
            output: 1,
        }),
        ..FakeModel::default()
    };
    let app = test::init_service(
        App::new()
            .app_data(proxy(
                app_pool.clone(),
                model.clone(),
                "http://127.0.0.1:9/",
            ))
            .configure(configure::<FakeModel>),
    )
    .await;
    let call = |t: String| {
        post(
            "/v1/bedrock/model/agent/converse",
            Some(&t),
            &converse_body("x"),
        )
        .to_request()
    };

    // Alice's session is near its USD 1: the next worst case passes it
    // (USD 0.0074 at 4,096 output tokens).
    db::record_usage(
        &app_pool,
        &wa,
        &sa,
        ModelUsage {
            input_tokens: 1,
            output_tokens: 1,
            input_cost: 995_000,
            output_cost: 0,
        },
    )
    .await
    .unwrap();
    let res = test::call_service(&app, call(token(&wa, &sa))).await;
    assert_eq!(res.status(), 429);
    let p: Value = test::read_body_json(res).await;
    assert_eq!(p["type"], "urn:shipsure:problem:model-budget-exhausted");
    assert_eq!(p["limit"], "session");
    // Bob is unaffected...
    let res = test::call_service(&app, call(token(&wb, &sb))).await;
    assert_eq!(res.status(), 200);
    // ...until the platform's monthly cap is near, which stops everyone.
    db::record_usage(
        &app_pool,
        &wb,
        &sb,
        ModelUsage {
            input_tokens: 1,
            output_tokens: 1,
            input_cost: 4_000_000,
            output_cost: 0,
        },
    )
    .await
    .unwrap();
    let res = test::call_service(&app, call(token(&wb, &sb))).await;
    assert_eq!(res.status(), 429);
    let p: Value = test::read_body_json(res).await;
    assert_eq!(p["limit"], "platform");
    assert_eq!(model.calls.lock().unwrap().len(), 1);
}

#[actix_web::test]
async fn a_database_that_does_not_answer_refuses_every_call() {
    // A pool to a port where nothing listens (fail closed, 0045 §6).
    let dead = lazy_pool(&PoolConfig {
        connect: Connect::Url("postgres://u:p@127.0.0.1:9/x".into()),
        max_connections: 1,
        acquire_timeout: Duration::from_secs(1),
        require_tls: false,
        root_cert: None,
    })
    .unwrap();
    let model = FakeModel {
        status: 200,
        ..FakeModel::default()
    };
    let app = test::init_service(
        App::new()
            .app_data(proxy(dead, model.clone(), "http://127.0.0.1:9/"))
            .configure(configure::<FakeModel>),
    )
    .await;
    let ws = WorkspaceId::parse("ws_01jq0000000000000000000000").unwrap();
    let ses = BuilderSessionId::parse("ses_01jq0000000000000000000000").unwrap();
    let res = test::call_service(
        &app,
        post(
            "/v1/bedrock/model/agent/converse",
            Some(&token(&ws, &ses)),
            &converse_body("x"),
        )
        .to_request(),
    )
    .await;
    assert_eq!(res.status(), 503);
    let res = test::call_service(&app, test::TestRequest::get().uri("/readyz").to_request()).await;
    assert_eq!(res.status(), 503);
    assert!(model.calls.lock().unwrap().is_empty());
}

#[actix_web::test]
async fn the_runner_reaches_only_its_own_sessions_chat() {
    let database = TestDatabase::start().expect("database");
    let app_pool = pools(&database).await;
    let (wa, sa) = session(&app_pool, "alice").await;
    let (wb, sb) = session(&app_pool, "bob").await;
    let app = test::init_service(
        App::new()
            .app_data(proxy(
                app_pool.clone(),
                FakeModel::default(),
                "http://127.0.0.1:9/",
            ))
            .configure(configure::<FakeModel>),
    )
    .await;
    let ta = token(&wa, &sa);
    let reply =
        json!({"content": format!("Klart. Nyckeln {} togs bort.", aws_key()), "client_key": "r1"});
    let res = test::call_service(
        &app,
        post("/v1/session/messages", Some(&ta), &reply).to_request(),
    )
    .await;
    assert_eq!(res.status(), 201);
    let m: Value = test::read_body_json(res).await;
    assert_eq!(m["author"], "agent");
    assert!(!m["content"].as_str().unwrap().contains(&aws_key()));
    // The same key again returns the first message.
    let res = test::call_service(
        &app,
        post("/v1/session/messages", Some(&ta), &reply).to_request(),
    )
    .await;
    assert_eq!(res.status(), 200);

    let list = |t: &str| {
        test::TestRequest::get()
            .uri("/v1/session/messages")
            .insert_header(("host", HOST))
            .insert_header(("authorization", format!("Bearer {t}")))
            .to_request()
    };
    let res = test::call_service(&app, list(&ta)).await;
    let mine: Vec<Value> = test::read_body_json(res).await;
    assert_eq!(mine.len(), 1);
    // Bob's runner sees none of it.
    let res = test::call_service(&app, list(&token(&wb, &sb))).await;
    let his: Vec<Value> = test::read_body_json(res).await;
    assert!(his.is_empty());
    // A validly signed credential pairing alice's session with bob's
    // workspace finds nothing: row-level security hides the session.
    let crossed = token(&wb, &sa);
    let res = test::call_service(&app, list(&crossed)).await;
    assert_eq!(res.status(), 401);
    let res = test::call_service(
        &app,
        post("/v1/session/messages", Some(&crossed), &reply).to_request(),
    )
    .await;
    assert_eq!(res.status(), 401);

    // Checkpoints: well-formed and key-free only.
    let commit = "a".repeat(40);
    let ok = json!({"commit": commit, "summary": "La till en knapp", "technical_summary": "Added a button component."});
    let res = test::call_service(
        &app,
        post("/v1/session/checkpoints", Some(&ta), &ok).to_request(),
    )
    .await;
    assert_eq!(res.status(), 202);
    for bad in [
        json!({"commit": "A".repeat(40), "summary": "s", "technical_summary": "t"}),
        json!({"commit": "a".repeat(39), "summary": "s", "technical_summary": "t"}),
        json!({"commit": commit, "summary": "", "technical_summary": "t"}),
        json!({"commit": commit, "summary": "s".repeat(201), "technical_summary": "t"}),
        json!({"commit": commit, "summary": aws_key(), "technical_summary": "t"}),
        json!({"commit": commit, "summary": "s"}),
    ] {
        let res = test::call_service(
            &app,
            post("/v1/session/checkpoints", Some(&ta), &bad).to_request(),
        )
        .await;
        assert_eq!(res.status(), 400, "{bad}");
    }
    let res = test::call_service(
        &app,
        post("/v1/session/checkpoints", Some(&crossed), &ok).to_request(),
    )
    .await;
    assert_eq!(res.status(), 401);
}

#[actix_web::test]
async fn git_tokens_come_from_the_worker_with_the_credential() {
    let database = TestDatabase::start().expect("database");
    let app_pool = pools(&database).await;
    let (ws, ses) = session(&app_pool, "alice").await;
    let expected = token(&ws, &ses);
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_in = Arc::clone(&seen);
    let server = HttpServer::new(move || {
        let seen = Arc::clone(&seen_in);
        App::new().route(
            "/internal/git-token",
            web::post().to(move |req: actix_web::HttpRequest| {
                let seen = Arc::clone(&seen);
                async move {
                    let header = |name: &str| {
                        req.headers()
                            .get(name)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned()
                    };
                    seen.lock().unwrap().extend([
                        header("authorization"),
                        header("user-agent"),
                        header("x-forwarded-for"),
                    ]);
                    HttpResponse::Ok()
                        .json(json!({"token": "fake", "expires_at": "2026-12-24T12:00:00Z"}))
                }
            }),
        )
    })
    .bind("127.0.0.1:0")
    .unwrap();
    let port = server.addrs()[0].port();
    let running = server.run();
    let handle = running.handle();
    actix_web::rt::spawn(running);
    let worker = format!("http://127.0.0.1:{port}/internal/git-token");
    let app = test::init_service(
        App::new()
            .app_data(proxy(app_pool.clone(), FakeModel::default(), &worker))
            .configure(configure::<FakeModel>),
    )
    .await;
    let res = test::call_service(
        &app,
        post("/v1/session/git-token", Some(&expected), &json!({}))
            .insert_header(("x-forwarded-for", "203.0.113.7, 10.0.0.1"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.headers()
            .get("cache-control")
            .unwrap()
            .to_str()
            .unwrap(),
        "no-store"
    );
    let body: Value = test::read_body_json(res).await;
    assert_eq!(body["token"], "fake");
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [
            format!("Bearer {expected}"),
            shipsure_model_proxy::USER_AGENT.to_owned(),
            "203.0.113.7, 10.0.0.1".to_owned(),
        ]
    );
    handle.stop(true).await;
}
