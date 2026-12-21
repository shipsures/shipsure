//! Egress proxy entry point (decision 0041). `BIND_ADDR` (default
//! `0.0.0.0:3128`) and `ALLOW_HOSTS` (comma-separated; required, never
//! empty). `shipsure-egress-proxy healthcheck` is the container health check.
#![forbid(unsafe_code)]

use std::{env, sync::Arc};

use shipsure_domain::net::HostAllowList;
use shipsure_egress_proxy::{Policy, SystemResolver, serve};
use tokio::{net::TcpListener, sync::watch};

#[derive(Debug, thiserror::Error)]
enum StartupError {
    #[error("ALLOW_HOSTS is missing or empty")]
    NoAllowList,
    #[error(transparent)]
    Telemetry(#[from] shipsure_telemetry::TelemetryError),
    #[error(transparent)]
    Probe(#[from] shipsure_telemetry::probe::ProbeError),
    #[error("server error")]
    Io(#[from] std::io::Error),
}

#[tokio::main]
async fn main() -> Result<(), StartupError> {
    let bind = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3128".to_owned());
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        use shipsure_telemetry::probe;
        probe::healthz(probe::loopback(&bind)?, probe::PROBE_TIMEOUT)?;
        return Ok(());
    }
    let _telemetry = shipsure_telemetry::init("shipsure-egress-proxy")?;
    let allow = HostAllowList::parse(&env::var("ALLOW_HOSTS").unwrap_or_default());
    if allow.is_empty() {
        return Err(StartupError::NoAllowList);
    }
    let listener = TcpListener::bind(&bind).await?;
    tracing::info!(%bind, ?allow, "egress proxy listening");
    let (stop_tx, stop_rx) = watch::channel(false);
    let server = tokio::spawn(serve(
        listener,
        Arc::new(Policy::production(allow)),
        Arc::new(SystemResolver),
        stop_rx,
    ));
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    let _ = stop_tx.send(true);
    let _ = server.await;
    tracing::info!("stopped");
    Ok(())
}
