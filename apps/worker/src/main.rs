//! Worker entry point: the outbox relay and the queue consumer run until
//! SIGTERM, and a small HTTP server answers `/healthz` and `/readyz` (the
//! database answers) for the load balancer and ECS.
#![forbid(unsafe_code)]

use shipsure_telemetry::metrics::WorkerMetrics;
use std::{env, sync::Arc, time::Duration};

use actix_web::{App, HttpResponse, HttpServer, web};
use shipsure_db::{PgPool, PoolConfig, lazy_pool};
use shipsure_providers_aws::SqsQueue;
use shipsure_worker::{
    PlatformHandler, consume_once, queue_ping, relay_once,
    repositories::{self, Repositories},
    sessions::{self, Sessions},
    templates::Templates,
};
use tokio::sync::watch;

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("missing environment variable {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Telemetry(#[from] shipsure_telemetry::TelemetryError),
    #[error(transparent)]
    Db(#[from] shipsure_db::DbError),
    #[error("server error")]
    Io(#[from] std::io::Error),
    #[error("cannot queue a ping: {0}")]
    Ping(String),
    #[error("restore check failed: {0}")]
    Restore(String),
    #[error("unhealthy: {0}")]
    Probe(#[from] shipsure_telemetry::probe::ProbeError),
    #[error(transparent)]
    Templates(#[from] shipsure_worker::templates::TemplateError),
    #[error("GitHub check failed: {0}")]
    GitHubCheck(String),
}

/// The sandbox runtime, where one is configured (`SANDBOX_CLUSTER` and
/// friends, decision 0041).
async fn sandboxes() -> Option<Arc<dyn sessions::SandboxRuntime>> {
    let cluster = env::var("SANDBOX_CLUSTER").ok().filter(|c| !c.is_empty())?;
    let config = shipsure_providers_aws::EcsSandboxConfig {
        cluster,
        task_definition: env::var("SANDBOX_TASK_DEFINITION").ok()?,
        subnets: env::var("SANDBOX_SUBNETS")
            .ok()?
            .split(',')
            .map(str::to_owned)
            .collect(),
        security_group: env::var("SANDBOX_SECURITY_GROUP").ok()?,
    };
    Some(Arc::new(
        shipsure_providers_aws::EcsSandboxes::from_env(config).await,
    ))
}

/// The GitHub App client, if the owner has stored the App's key
/// (`GITHUB_APP_SECRET`, read at run time with the task role; never in the
/// environment). Without it, repository jobs fail and wait for a retry.
async fn github() -> Option<shipsure_github::GitHub> {
    let (Ok(secret_id), Ok(org)) = (env::var("GITHUB_APP_SECRET"), env::var("GITHUB_ORG")) else {
        tracing::warn!("GitHub App not configured");
        return None;
    };
    let secret = match shipsure_providers_aws::secrets::read_secret(&secret_id).await {
        Ok(s) => s,
        Err(error) => {
            tracing::warn!(%error, "GitHub App key not available");
            return None;
        }
    };
    match shipsure_github::AppCredentials::from_secret(&secret)
        .and_then(|c| shipsure_github::GitHub::new(&org, c))
    {
        Ok(gh) => Some(gh),
        Err(error) => {
            tracing::warn!(%error, "GitHub App key not usable");
            None
        }
    }
}

fn templates() -> Result<Templates, StartupError> {
    let dir: String = var_or("TEMPLATES_DIR", "/usr/share/shipsure/templates".to_owned())?;
    Ok(Templates::load(std::path::Path::new(&dir))?)
}

fn var(name: &'static str) -> Result<String, StartupError> {
    env::var(name).map_err(|_| StartupError::Missing(name))
}

fn var_or<T: std::str::FromStr>(name: &'static str, default: T) -> Result<T, StartupError> {
    env::var(name).map_or(Ok(default), |v| {
        v.parse().map_err(|_| StartupError::Invalid(name))
    })
}

const IDLE: Duration = Duration::from_secs(2);
const REAP_EVERY: Duration = Duration::from_secs(30);
const BACKOFF: Duration = Duration::from_secs(5);
const LONG_POLL: Duration = Duration::from_secs(20);
const DATABASE_PATIENCE: Duration = Duration::from_secs(300);

/// Wait until the database answers before a loop starts. Until the deploy's
/// migration task has run, the application role cannot sign in, and each
/// loop logged a warning every few seconds (23 per deploy, 2026-12-27). Logs
/// once at info, and warns once if it is still waiting after five minutes.
/// False when the worker is stopping.
async fn database_ready(
    pool: &PgPool,
    stop: &mut watch::Receiver<bool>,
    task: &'static str,
) -> bool {
    let started = tokio::time::Instant::now();
    let mut warned = false;
    let mut logged = false;
    while !*stop.borrow() {
        if shipsure_db::ping(pool, Duration::from_secs(3))
            .await
            .is_ok()
        {
            if logged {
                tracing::info!(task, "database ready");
            }
            return true;
        }
        if !logged {
            tracing::info!(task, "waiting for the database");
            logged = true;
        }
        if !warned && started.elapsed() > DATABASE_PATIENCE {
            tracing::warn!(task, "database still not ready after five minutes");
            warned = true;
        }
        tokio::select! { () = tokio::time::sleep(BACKOFF) => {}, _ = stop.changed() => {} }
    }
    false
}

async fn relay_loop(pool: PgPool, queue: Arc<SqsQueue>, mut stop: watch::Receiver<bool>) {
    if !database_ready(&pool, &mut stop, "relay").await {
        return;
    }
    let metrics = WorkerMetrics::new(&shipsure_telemetry::metrics::meter());
    while !*stop.borrow() {
        let pause = match relay_once(&pool, queue.as_ref()).await {
            Ok(0) => IDLE,
            Ok(n) => {
                metrics.relayed(u64::try_from(n).unwrap_or(u64::MAX));
                tracing::info!(sent = n, "outbox relayed");
                Duration::ZERO
            }
            Err(error) => {
                tracing::warn!(%error, "relay failed");
                BACKOFF
            }
        };
        tokio::select! { () = tokio::time::sleep(pause) => {}, _ = stop.changed() => {} }
    }
}

async fn consume_loop(
    pool: PgPool,
    queue: Arc<SqsQueue>,
    handler: PlatformHandler,
    mut stop: watch::Receiver<bool>,
) {
    if !database_ready(&pool, &mut stop, "consumer").await {
        return;
    }
    let metrics = WorkerMetrics::new(&shipsure_telemetry::metrics::meter());
    while !*stop.borrow() {
        tokio::select! {
            result = consume_once(&pool, queue.as_ref(), &handler, LONG_POLL) => {
                match result {
                    Ok(c) if c.handled + c.duplicates + c.failed > 0 => {
                        metrics.messages("handled", u64::try_from(c.handled).unwrap_or(u64::MAX));
                        metrics.messages("duplicate", u64::try_from(c.duplicates).unwrap_or(u64::MAX));
                        metrics.messages("failed", u64::try_from(c.failed).unwrap_or(u64::MAX));
                        tracing::info!(handled = c.handled, duplicates = c.duplicates, failed = c.failed, "consumed");
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(%error, "receive failed");
                        tokio::time::sleep(BACKOFF).await;
                    }
                }
            }
            _ = stop.changed() => {}
        }
    }
}

async fn reap_loop(pool: PgPool, sessions: Sessions, mut stop: watch::Receiver<bool>) {
    if !database_ready(&pool, &mut stop, "reaper").await {
        return;
    }
    while !*stop.borrow() {
        match sessions.reap(&pool).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(ended = n, "reaper ended sessions"),
            Err(error) => tracing::warn!(%error, "reaper failed"),
        }
        tokio::select! { () = tokio::time::sleep(REAP_EVERY) => {}, _ = stop.changed() => {} }
    }
}

async fn readyz(pool: web::Data<PgPool>) -> HttpResponse {
    match shipsure_db::ping(&pool, Duration::from_secs(2)).await {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({ "status": "ready" })),
        Err(_) => HttpResponse::ServiceUnavailable()
            .content_type("application/problem+json")
            .json(serde_json::json!({ "type": "about:blank", "title": "Service Unavailable", "status": 503 })),
    }
}

#[actix_web::main]
async fn main() -> Result<(), StartupError> {
    // `shipsure-worker healthcheck`: the container health check (no shell in the image).
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        use shipsure_telemetry::probe;
        let bind: String = var_or("HEALTH_BIND_ADDR", "0.0.0.0:8081".to_owned())?;
        probe::healthz(probe::loopback(&bind)?, probe::PROBE_TIMEOUT)?;
        return Ok(());
    }
    // Flushes traces and metrics when main returns.
    let _telemetry = shipsure_telemetry::init("shipsure-worker")?;
    // `shipsure-worker alarm-check`: a one-off task the alarm drill runs with
    // the worker's task definition (M0.9 acceptance, decision 0031). It logs
    // exactly one ERROR line, which the worker's error alarm must turn into
    // an email to the owner, and touches nothing else.
    if env::args().nth(1).as_deref() == Some("alarm-check") {
        tracing::error!(
            drill = true,
            "alarm drill: deliberate error line, no action needed"
        );
        return Ok(());
    }
    // The GitHub one-off tasks use no database: they run before the pool is
    // configured, so their task definition needs no database settings.
    // `shipsure-worker github-check`: a one-off task the deploy runs (M1.5
    // acceptance) against the real apps organisation, with the worker's
    // role, the only one that may read the App key.
    if env::args().nth(1).as_deref() == Some("github-check") {
        let gh = github().await.ok_or_else(|| {
            StartupError::GitHubCheck(
                "the GitHub App key is not stored; see docs/runbooks/github-app.md".to_owned(),
            )
        })?;
        let run = env::var("CHECK_RUN").unwrap_or_else(|_| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
                .to_string()
        });
        let report = repositories::check(&gh, &templates()?, &run)
            .await
            .map_err(|e| StartupError::GitHubCheck(e.to_string()))?;
        tracing::info!(?report, "GitHub check");
        return if report.passed() {
            Ok(())
        } else {
            Err(StartupError::GitHubCheck(format!("{report:?}")))
        };
    }
    // `shipsure-worker github-cleanup`: a one-off task the deploy runs after
    // the browser tests: deletes this environment's `e2e-` repositories.
    if env::args().nth(1).as_deref() == Some("github-cleanup") {
        let gh = github().await.ok_or_else(|| {
            StartupError::GitHubCheck("the GitHub App key is not stored".to_owned())
        })?;
        let environment = var("ENVIRONMENT")?;
        let deleted = sessions::cleanup_test_repositories(&gh, &environment)
            .await
            .map_err(|e| StartupError::GitHubCheck(e.to_string()))?;
        tracing::info!(count = deleted.len(), ?deleted, "test repositories deleted");
        return Ok(());
    }
    let pool = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::from_env()?,
        root_cert: env::var_os("DB_ROOT_CERT").map(Into::into),
        max_connections: var_or("DB_MAX_CONNECTIONS", 3)?,
        acquire_timeout: Duration::from_secs(var_or("DB_ACQUIRE_TIMEOUT_SECS", 3)?),
        require_tls: var_or("DB_REQUIRE_TLS", true)?,
    })?;
    // `shipsure-worker migrate`: a one-off task, run as the migration role
    // before a deploy. Applies migrations, then lets the application role sign
    // in with APP_DB_PASSWORD (both injected from Secrets Manager).
    if env::args().nth(1).as_deref() == Some("migrate") {
        shipsure_db::migrate(&pool).await?;
        tracing::info!("migrations applied");
        if let Ok(password) = env::var("APP_DB_PASSWORD") {
            shipsure_db::set_app_role_password(&pool, &password).await?;
            tracing::info!(role = shipsure_db::APP_ROLE, "application role can sign in");
        }
        return Ok(());
    }
    // `shipsure-worker ping`: a one-off task the deploy check runs. It queues
    // one ping through the outbox; the running worker relays and handles it.
    if env::args().nth(1).as_deref() == Some("ping") {
        let id = queue_ping(&pool)
            .await
            .map_err(|e| StartupError::Ping(e.to_string()))?;
        tracing::info!(message_id = %id, "ping queued");
        return Ok(());
    }
    // `shipsure-worker restore-check`: a one-off task the restore drill runs
    // against a restored copy (DB_HOST overridden). Fails unless the copy has
    // every migration and the data written before the restore point.
    if env::args().nth(1).as_deref() == Some("restore-check") {
        let report = shipsure_db::restore_report(&pool).await?;
        tracing::info!(
            migrations_expected = report.migrations_expected,
            migrations_applied = report.migrations_applied,
            processed_messages = report.processed_messages,
            "restored copy read"
        );
        return report.verdict().map_err(StartupError::Restore);
    }
    // `shipsure-worker checkpoint-seed <workspace> <session>`: a one-off
    // task the deploy's browser test runs (M1.7 acceptance). It changes the
    // page title of a browser-test project on the session's branch and
    // records the checkpoint; any other repository is refused.
    if env::args().nth(1).as_deref() == Some("checkpoint-seed") {
        let gh = github().await.ok_or_else(|| {
            StartupError::GitHubCheck("the GitHub App key is not stored".to_owned())
        })?;
        let arg = |n: usize| env::args().nth(n).unwrap_or_default();
        let workspace = shipsure_domain::ids::WorkspaceId::parse(&arg(2))
            .map_err(|e| StartupError::GitHubCheck(e.to_string()))?;
        let session = shipsure_domain::ids::BuilderSessionId::parse(&arg(3))
            .map_err(|e| StartupError::GitHubCheck(e.to_string()))?;
        let id = shipsure_worker::checkpoints::seed(&pool, &gh, &workspace, &session)
            .await
            .map_err(|e| StartupError::GitHubCheck(e.to_string()))?;
        tracing::info!(checkpoint_id = %id, "checkpoint seeded");
        return Ok(());
    }
    let mut repositories = Repositories::new(github().await, templates()?);
    if let Ok(environment) = env::var("ENVIRONMENT") {
        repositories = repositories.tagged(&environment);
    }
    // Signs sandboxes' model-proxy credentials and checks them for git
    // tokens (decision 0045 §3). Injected from Secrets Manager.
    let model_keys = env::var("MODEL_KEY")
        .ok()
        .and_then(|k| shipsure_domain::model::ModelKeys::new(k.as_bytes()).ok())
        .map(Arc::new);
    if model_keys.is_none() {
        tracing::warn!("MODEL_KEY missing or too short: builder sessions cannot start");
    }
    let sessions = match (sandboxes().await, &model_keys) {
        (Some(runtime), Some(keys)) => Some(Sessions::new(
            runtime,
            repositories.github(),
            Arc::clone(keys),
        )),
        _ => None,
    };
    if sessions.is_none() {
        tracing::warn!("no sandbox runtime configured: builder sessions cannot start");
    }
    let git_tokens = model_keys.map(|keys| {
        web::Data::new(shipsure_worker::git_tokens::GitTokens::new(
            keys,
            repositories.github(),
            pool.clone(),
        ))
    });
    let handler = PlatformHandler {
        pool: pool.clone(),
        repositories,
        sessions: sessions.clone(),
    };
    let queue = Arc::new(SqsQueue::from_env(var("QUEUE_URL")?).await);
    let bind: String = var_or("HEALTH_BIND_ADDR", "0.0.0.0:8081".to_owned())?;

    let (stop_tx, stop_rx) = watch::channel(false);
    let relay = tokio::spawn(relay_loop(pool.clone(), queue.clone(), stop_rx.clone()));
    let reap = sessions.map(|s| tokio::spawn(reap_loop(pool.clone(), s, stop_rx.clone())));
    let consume = tokio::spawn(consume_loop(pool.clone(), queue, handler, stop_rx));

    let health_pool = web::Data::new(pool);
    tracing::info!(%bind, "starting");
    HttpServer::new(move || {
        let mut app = App::new();
        if let Some(tokens) = &git_tokens {
            // Reached only from the model proxy (its security group).
            app = app.app_data(tokens.clone()).route(
                "/internal/git-token",
                web::post().to(shipsure_worker::git_tokens::route),
            );
        }
        app.app_data(health_pool.clone())
            .route(
                "/healthz",
                web::get().to(|| async {
                    HttpResponse::Ok().json(serde_json::json!({ "status": "ok" }))
                }),
            )
            .route("/readyz", web::get().to(readyz))
    })
    .bind(&bind)?
    .workers(2)
    .shutdown_timeout(25)
    .run()
    .await?;

    // The HTTP server returns on SIGTERM; stop the loops and let in-flight
    // work finish.
    let _ = stop_tx.send(true);
    let _ = tokio::join!(relay, consume);
    if let Some(reap) = reap {
        let _ = reap.await;
    }
    tracing::info!("stopped");
    Ok(())
}
