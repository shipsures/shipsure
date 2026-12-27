//! Logs, traces and metrics (decision 0031).
//!
//! - Logs: JSON on standard output, one object per line, with the current
//!   span's fields (request id, trace id). They never contain secrets or
//!   personal data beyond ids (docs/BRIEF.md §5 Audit).
//! - Traces and metrics: OpenTelemetry, exported over OTLP/HTTP when
//!   `OTEL_EXPORTER_OTLP_ENDPOINT` is set (in AWS, the collector sidecar on
//!   the task's loopback). Without it, for local runs and tests, only logs.
//!
//! Spans and metrics name route templates, never raw paths, query strings,
//! headers or bodies.
#![forbid(unsafe_code)]

pub mod metrics;
pub mod probe;
pub mod requests;

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{MetricExporter, SpanExporter, WithExportConfig as _};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::SdkTracerProvider;
use std::time::Duration;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

/// The standard OpenTelemetry variable that switches export on.
pub const OTLP_ENDPOINT_VAR: &str = "OTEL_EXPORTER_OTLP_ENDPOINT";

/// How often metrics are exported.
const METRIC_INTERVAL: Duration = Duration::from_secs(30);
/// Export deadline, so a missing collector never blocks a request or shutdown.
const EXPORT_TIMEOUT: Duration = Duration::from_secs(5);

/// Errors while installing telemetry.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    /// A global logger was already installed.
    #[error("logging is already initialised")]
    AlreadyInitialised,
    /// An OpenTelemetry exporter could not be built.
    #[error("cannot build the {0} exporter")]
    Exporter(&'static str),
}

/// Keeps the exporters alive; flushes and stops them when dropped.
#[must_use = "telemetry stops exporting when the guard is dropped"]
#[derive(Debug, Default)]
pub struct Telemetry {
    tracer: Option<SdkTracerProvider>,
    meter: Option<SdkMeterProvider>,
}

impl Telemetry {
    /// Whether traces and metrics are exported (not only logged).
    #[must_use]
    pub fn exporting(&self) -> bool {
        self.tracer.is_some()
    }

    /// Flush what is buffered and stop the exporters.
    pub fn shutdown(&mut self) {
        if let Some(tracer) = self.tracer.take()
            && let Err(error) = tracer.shutdown()
        {
            tracing::warn!(%error, "trace export did not shut down cleanly");
        }
        if let Some(meter) = self.meter.take()
            && let Err(error) = meter.shutdown()
        {
            tracing::warn!(%error, "metric export did not shut down cleanly");
        }
    }
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Build the trace and meter providers for `service` exporting to
/// `endpoint` (OTLP/HTTP base URL, for example `http://127.0.0.1:4318`).
///
/// # Errors
/// [`TelemetryError::Exporter`] if an exporter cannot be built.
pub fn providers(
    service: &'static str,
    endpoint: &str,
) -> Result<(SdkTracerProvider, SdkMeterProvider), TelemetryError> {
    let base = endpoint.trim_end_matches('/');
    let resource = Resource::builder().with_service_name(service).build();
    let spans = SpanExporter::builder()
        .with_http()
        .with_endpoint(format!("{base}/v1/traces"))
        .with_timeout(EXPORT_TIMEOUT)
        .build()
        .map_err(|_| TelemetryError::Exporter("trace"))?;
    let tracer = SdkTracerProvider::builder()
        .with_batch_exporter(spans)
        .with_resource(resource.clone())
        .build();
    let metrics = MetricExporter::builder()
        .with_http()
        .with_endpoint(format!("{base}/v1/metrics"))
        .with_timeout(EXPORT_TIMEOUT)
        .build()
        .map_err(|_| TelemetryError::Exporter("metric"))?;
    let meter = SdkMeterProvider::builder()
        .with_reader(
            PeriodicReader::builder(metrics)
                .with_interval(METRIC_INTERVAL)
                .build(),
        )
        .with_resource(resource)
        .build();
    Ok((tracer, meter))
}

/// Install logging, and tracing and metrics export when
/// `OTEL_EXPORTER_OTLP_ENDPOINT` is set. The level comes from `RUST_LOG`
/// (default `info`). Keep the returned guard until the service stops.
///
/// # Errors
/// [`TelemetryError::AlreadyInitialised`] if called twice;
/// [`TelemetryError::Exporter`] if an exporter cannot be built.
pub fn init(service: &'static str) -> Result<Telemetry, TelemetryError> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let logs = fmt::layer()
        .json()
        .flatten_event(true)
        .with_current_span(true)
        .with_target(false);
    let endpoint = std::env::var(OTLP_ENDPOINT_VAR)
        .ok()
        .filter(|v| !v.trim().is_empty());
    let mut telemetry = Telemetry::default();
    let traces = match endpoint.as_deref() {
        Some(endpoint) => {
            let (tracer, meter) = providers(service, endpoint)?;
            opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
            opentelemetry::global::set_meter_provider(meter.clone());
            let layer = tracing_opentelemetry::layer().with_tracer(tracer.tracer(service));
            telemetry.tracer = Some(tracer);
            telemetry.meter = Some(meter);
            Some(layer)
        }
        None => None,
    };
    tracing_subscriber::registry()
        .with(filter)
        .with(logs)
        .with(traces)
        .try_init()
        .map_err(|_| TelemetryError::AlreadyInitialised)?;
    tracing::info!(
        service,
        exporting = telemetry.exporting(),
        "telemetry initialised"
    );
    Ok(telemetry)
}
