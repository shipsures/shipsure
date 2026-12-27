//! Model proxy entry point (decision 0045). Settings:
//!
//! - `BIND_ADDR` (default `0.0.0.0:8080`), `MODEL_PROXY_HOST` (the
//!   CloudFront distribution's host name);
//! - `MODEL_KEY` (injected from Secrets Manager);
//! - `MODEL_ID`, `ALLOWED_MODELS` (comma-separated), `MODEL_PRICE_INPUT_USD`
//!   and `MODEL_PRICE_OUTPUT_USD` (per million tokens), `AWS_REGION`;
//! - `BUDGET_SESSION_USD`, `BUDGET_WORKSPACE_USD`, `BUDGET_PLATFORM_USD`,
//!   `MAX_OUTPUT_TOKENS`, `MAX_INPUT_TEXT_BYTES`;
//! - `WORKER_GIT_TOKEN_URL`;
//! - the database settings of `shipsure_db::Connect::from_env`.
//!
//! Every setting is required: a missing price or budget stops the service
//! from starting rather than defaulting (fail closed).
//! `shipsure-model-proxy healthcheck` is the container health check.
#![forbid(unsafe_code)]

use std::{env, time::Duration};

use actix_web::{App, HttpServer, web};
use shipsure_db::{PoolConfig, lazy_pool};
use shipsure_domain::model::ModelKeys;
use shipsure_model_proxy::{
    Proxy, Settings,
    budget::{Budgets, Price, parse_usd},
    configure,
    converse::RequestLimits,
};
use shipsure_providers_aws::{BedrockConfig, BedrockModels};
use shipsure_telemetry::metrics::ModelProxyMetrics;

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("missing or invalid environment variable {0}")]
    Var(&'static str),
    #[error(transparent)]
    Telemetry(#[from] shipsure_telemetry::TelemetryError),
    #[error(transparent)]
    Probe(#[from] shipsure_telemetry::probe::ProbeError),
    #[error(transparent)]
    Db(#[from] shipsure_db::DbError),
    #[error("model client: {0}")]
    Models(#[from] shipsure_providers::ModelError),
    #[error("HTTP client: {0}")]
    Client(#[from] reqwest::Error),
    #[error("server error")]
    Io(#[from] std::io::Error),
}

fn var(name: &'static str) -> Result<String, StartupError> {
    env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or(StartupError::Var(name))
}

fn usd(name: &'static str) -> Result<u64, StartupError> {
    parse_usd(&var(name)?).ok_or(StartupError::Var(name))
}

fn number<T: std::str::FromStr>(name: &'static str) -> Result<T, StartupError> {
    var(name)?.parse().map_err(|_| StartupError::Var(name))
}

fn var_or<T: std::str::FromStr>(name: &'static str, default: T) -> Result<T, StartupError> {
    env::var(name).map_or(Ok(default), |v| {
        v.parse().map_err(|_| StartupError::Var(name))
    })
}

#[actix_web::main]
async fn main() -> Result<(), StartupError> {
    let bind = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        use shipsure_telemetry::probe;
        probe::healthz(probe::loopback(&bind)?, probe::PROBE_TIMEOUT)?;
        return Ok(());
    }
    let _telemetry = shipsure_telemetry::init("shipsure-model-proxy")?;
    let keys =
        ModelKeys::new(var("MODEL_KEY")?.as_bytes()).map_err(|_| StartupError::Var("MODEL_KEY"))?;
    let model_id = var("MODEL_ID")?;
    let allowed: Vec<String> = var("ALLOWED_MODELS")?
        .split(',')
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty())
        .collect();
    if !allowed.contains(&model_id) {
        return Err(StartupError::Var("MODEL_ID"));
    }
    let settings = Settings {
        host: var("MODEL_PROXY_HOST")?.to_ascii_lowercase(),
        model_id,
        price: Price {
            input: usd("MODEL_PRICE_INPUT_USD")?,
            output: usd("MODEL_PRICE_OUTPUT_USD")?,
        },
        budgets: Budgets {
            session: usd("BUDGET_SESSION_USD")?,
            workspace: usd("BUDGET_WORKSPACE_USD")?,
            platform: usd("BUDGET_PLATFORM_USD")?,
        },
        limits: RequestLimits {
            max_text_bytes: number("MAX_INPUT_TEXT_BYTES")?,
            max_output_tokens: number("MAX_OUTPUT_TOKENS")?,
        },
        worker_git_token_url: var("WORKER_GIT_TOKEN_URL")?,
    };
    let db = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::from_env()?,
        root_cert: env::var_os("DB_ROOT_CERT").map(Into::into),
        max_connections: var_or("DB_MAX_CONNECTIONS", 5)?,
        acquire_timeout: Duration::from_secs(var_or("DB_ACQUIRE_TIMEOUT_SECS", 3)?),
        require_tls: var_or("DB_REQUIRE_TLS", true)?,
    })?;
    let models = BedrockModels::from_env(BedrockConfig::new(&var("AWS_REGION")?, allowed)).await?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(15))
        .build()?;
    tracing::info!(model = %settings.model_id, host = %settings.host, "model proxy settings");
    let proxy = web::Data::new(Proxy {
        settings,
        keys,
        db,
        models,
        client,
        metrics: ModelProxyMetrics::new(&shipsure_telemetry::metrics::meter()),
    });
    tracing::info!(%bind, "model proxy listening");
    HttpServer::new(move || {
        App::new()
            .app_data(proxy.clone())
            .wrap(tracing_actix_web::TracingLogger::<
                shipsure_telemetry::requests::RequestLog,
            >::new())
            .configure(configure::<BedrockModels>)
    })
    .bind(&bind)?
    // Streams can run for minutes; give them time to finish on shutdown.
    .shutdown_timeout(110)
    .run()
    .await?;
    tracing::info!("stopped");
    Ok(())
}
