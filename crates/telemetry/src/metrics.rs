//! Application metrics (decision 0031). Names follow the OpenTelemetry
//! semantic conventions where one exists. Attributes are low-cardinality:
//! route templates and status classes, never ids, raw paths or user data.

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram, Meter};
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
