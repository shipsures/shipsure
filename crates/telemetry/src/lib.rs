//! Structured JSON logging setup. Logs go to standard output, one JSON object
//! per line, and never contain secrets or personal data beyond ids
//! (docs/BRIEF.md §5 Audit). OpenTelemetry export to CloudWatch is added with
//! the observability baseline (M0.9).
#![forbid(unsafe_code)]

pub mod probe;

use tracing_subscriber::{EnvFilter, fmt, prelude::*};

/// Errors while installing the logger.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    /// A global logger was already installed.
    #[error("logging is already initialised")]
    AlreadyInitialised,
}

/// Install JSON logging for `service`. The level comes from `RUST_LOG`
/// (default `info`).
///
/// # Errors
/// Returns [`TelemetryError::AlreadyInitialised`] if called twice.
pub fn init(service: &'static str) -> Result<(), TelemetryError> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(
            fmt::layer()
                .json()
                .flatten_event(true)
                .with_current_span(true)
                .with_target(false),
        )
        .try_init()
        .map_err(|_| TelemetryError::AlreadyInitialised)?;
    tracing::info!(service, "logging initialised");
    Ok(())
}
