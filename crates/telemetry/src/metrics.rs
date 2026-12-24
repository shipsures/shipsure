//! Application metrics (decision 0031). Names follow the OpenTelemetry
//! semantic conventions where one exists. Attributes are low-cardinality:
//! route templates and status classes, never ids, raw paths or user data.

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge, Histogram, Meter};
use std::time::Duration;

/// The meter all Shipsure instruments come from.
#[must_use]
pub fn meter() -> Meter {
    opentelemetry::global::meter("shipsure")
}

/// `1xx`..`5xx` for an HTTP status code.
#[must_use]
pub fn status_class(status: u16) -> &'static str {
    match status {
        100..=199 => "1xx",
        200..=299 => "2xx",
        300..=399 => "3xx",
        400..=499 => "4xx",
        _ => "5xx",
    }
}

/// HTTP server instruments: `http.server.request.duration` (seconds).
#[derive(Clone)]
pub struct HttpServerMetrics {
    duration: Histogram<f64>,
}

impl HttpServerMetrics {
    /// Instruments from `meter`.
    #[must_use]
    pub fn new(meter: &Meter) -> Self {
        Self {
            duration: meter
                .f64_histogram("http.server.request.duration")
                .with_unit("s")
                .with_description("Duration of HTTP server requests")
                .build(),
        }
    }

    /// Record one request. `route` is the matched route template (for
    /// example `/v1/me`), or `unmatched`.
    pub fn record(&self, method: &str, route: &str, status: u16, elapsed: Duration) {
        self.duration.record(
            elapsed.as_secs_f64(),
            &[
                KeyValue::new("http.request.method", method.to_owned()),
                KeyValue::new("http.route", route.to_owned()),
                KeyValue::new("http.response.status_code", i64::from(status)),
                KeyValue::new("shipsure.status_class", status_class(status)),
            ],
        );
    }
}

/// Worker instruments: messages handled, skipped as duplicates and failed.
#[derive(Clone)]
pub struct WorkerMetrics {
    messages: Counter<u64>,
    relayed: Counter<u64>,
}

impl WorkerMetrics {
    /// Instruments from `meter`.
    #[must_use]
    pub fn new(meter: &Meter) -> Self {
        Self {
            messages: meter
                .u64_counter("shipsure.worker.messages")
                .with_description("Queue messages by outcome")
                .build(),
            relayed: meter
                .u64_counter("shipsure.worker.outbox.relayed")
                .with_description("Outbox rows sent to the queue")
                .build(),
        }
    }

    /// Count messages with `outcome` (`handled`, `duplicate`, `failed`).
    pub fn messages(&self, outcome: &'static str, n: u64) {
        if n > 0 {
            self.messages.add(n, &[KeyValue::new("outcome", outcome)]);
        }
    }

    /// Count outbox rows relayed to the queue.
    pub fn relayed(&self, n: u64) {
        if n > 0 {
            self.relayed.add(n, &[]);
        }
    }
}

/// Model-proxy instruments (decision 0045 §7). Attributes are outcomes,
/// reasons and key kinds, never ids or content.
#[derive(Clone)]
pub struct ModelProxyMetrics {
    calls: Counter<u64>,
    tokens: Counter<u64>,
    cost: Counter<u64>,
    refusals: Counter<u64>,
    redactions: Counter<u64>,
    platform_spend: Gauge<u64>,
    latency: Histogram<f64>,
}

impl ModelProxyMetrics {
    /// Instruments from `meter`.
    #[must_use]
    pub fn new(meter: &Meter) -> Self {
        Self {
            calls: meter
                .u64_counter("shipsure.model.calls")
                .with_description("Model calls by outcome")
                .build(),
            tokens: meter
                .u64_counter("shipsure.model.tokens")
                .with_description("Model tokens by direction")
                .build(),
            cost: meter
                .u64_counter("shipsure.model.cost")
                .with_unit("usd_micro")
                .with_description("Model cost, micro-dollars")
                .build(),
            refusals: meter
                .u64_counter("shipsure.model.refusals")
                .with_description("Requests refused by reason")
                .build(),
            redactions: meter
                .u64_counter("shipsure.model.redactions")
                .with_description("Key-like text removed before a model call, by kind")
                .build(),
            platform_spend: meter
                .u64_gauge("shipsure.model.platform_spend")
                .with_unit("usd_micro")
                .with_description("Platform model spend this calendar month, micro-dollars")
                .build(),
            latency: meter
                .f64_histogram("shipsure.model.duration")
                .with_unit("s")
                .with_description("Duration of model calls")
                .build(),
        }
    }

    /// One call ended with `outcome` (`ok`, `model_error`, `unavailable`,
    /// `stream_error`) after `elapsed`.
    pub fn call(&self, outcome: &'static str, elapsed: Duration) {
        let attrs = [KeyValue::new("outcome", outcome)];
        self.calls.add(1, &attrs);
        self.latency.record(elapsed.as_secs_f64(), &attrs);
    }

    /// Tokens used and what they cost.
    pub fn usage(&self, input: u64, output: u64, cost_micro: u64) {
        self.tokens
            .add(input, &[KeyValue::new("direction", "input")]);
        self.tokens
            .add(output, &[KeyValue::new("direction", "output")]);
        self.cost.add(cost_micro, &[]);
    }

    /// A refusal with `reason` (for example `credential`, `budget_platform`).
    pub fn refused(&self, reason: &'static str) {
        self.refusals.add(1, &[KeyValue::new("reason", reason)]);
    }

    /// A key of `kind` was redacted.
    pub fn redacted(&self, kind: &'static str) {
        self.redactions.add(1, &[KeyValue::new("kind", kind)]);
    }

    /// The platform's spend this month, as last read.
    pub fn platform_spend(&self, micro: u64) {
        self.platform_spend.record(micro, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_classes() {
        assert_eq!(status_class(101), "1xx");
        assert_eq!(status_class(200), "2xx");
        assert_eq!(status_class(303), "3xx");
        assert_eq!(status_class(404), "4xx");
        assert_eq!(status_class(503), "5xx");
        assert_eq!(status_class(999), "5xx");
    }
}
