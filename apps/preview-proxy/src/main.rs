//! Preview proxy entry point (decision 0041). Settings: `BIND_ADDR`
//! (default `0.0.0.0:8080`), `PREVIEW_HOST`, `PREVIEW_KEY` (injected from
//! Secrets Manager), `SANDBOX_CLUSTER`, `SANDBOX_CIDRS`, and `BUILDER_ORIGIN`
//! (the builder that may show previews in a frame; decision 0043).
//! `shipsure-preview-proxy healthcheck` is the container health check.
#![forbid(unsafe_code)]

use std::env;

use actix_web::{App, HttpServer, web};
use shipsure_domain::{net::parse_cidrs, preview::PreviewKeys};
use shipsure_preview_proxy::{Proxy, configure};
use shipsure_providers_aws::{EcsSandboxConfig, EcsSandboxes};

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("missing or invalid environment variable {0}")]
    Var(&'static str),
    #[error(transparent)]
    Telemetry(#[from] shipsure_telemetry::TelemetryError),
    #[error(transparent)]
    Probe(#[from] shipsure_telemetry::probe::ProbeError),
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

#[actix_web::main]
async fn main() -> Result<(), StartupError> {
    let bind = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        use shipsure_telemetry::probe;
        probe::healthz(probe::loopback(&bind)?, probe::PROBE_TIMEOUT)?;
        return Ok(());
    }
    let _telemetry = shipsure_telemetry::init("shipsure-preview-proxy")?;
    let keys = PreviewKeys::new(var("PREVIEW_KEY")?.as_bytes())
        .map_err(|_| StartupError::Var("PREVIEW_KEY"))?;
    let cidrs = parse_cidrs(&var("SANDBOX_CIDRS")?).ok_or(StartupError::Var("SANDBOX_CIDRS"))?;
    let locator = EcsSandboxes::from_env(EcsSandboxConfig {
        cluster: var("SANDBOX_CLUSTER")?,
        // Only finding sandboxes: the proxy never starts or stops one, and
        // its role could not.
        task_definition: String::new(),
        subnets: Vec::new(),
        security_group: String::new(),
    })
    .await;
    let mut proxy = Proxy::new(var("PREVIEW_HOST")?, keys, cidrs, locator)?;
    if let Ok(origin) = env::var("BUILDER_ORIGIN") {
        proxy = proxy.framed_by(&origin);
    }
    tracing::info!(frame = proxy.frame_ancestors(), "framing");
    let proxy = web::Data::new(proxy);
    tracing::info!(%bind, "preview proxy listening");
    HttpServer::new(move || {
        App::new()
            .app_data(proxy.clone())
            .wrap(tracing_actix_web::TracingLogger::<
                shipsure_telemetry::requests::RequestLog,
            >::new())
            .configure(configure::<EcsSandboxes>)
    })
    .bind(&bind)?
    .shutdown_timeout(25)
    .run()
    .await?;
    tracing::info!("stopped");
    Ok(())
}
