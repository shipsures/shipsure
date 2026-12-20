//! Traces and metrics really leave the process as OTLP/HTTP protobuf, on the
//! paths the collector sidecar listens on (decision 0031). A stand-in
//! collector records what arrives.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use opentelemetry::metrics::MeterProvider as _;
use opentelemetry::trace::{Tracer as _, TracerProvider as _};

#[derive(Debug, Clone)]
struct Received {
    path: String,
    content_type: String,
    body_len: usize,
}

/// A minimal HTTP server that answers 200 to every POST and records it.
fn stand_in_collector() -> std::io::Result<(String, Arc<Mutex<Vec<Received>>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let Ok(read_half) = stream.try_clone() else {
                continue;
            };
            let mut reader = BufReader::new(read_half);
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).is_err() {
                continue;
            }
            let path = request_line
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .to_owned();
            let (mut length, mut content_type) = (0usize, String::new());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() || line == "\r\n" || line.is_empty() {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                if let Some(v) = lower.strip_prefix("content-type:") {
                    content_type = v.trim().to_owned();
                }
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            if let Ok(mut seen) = record.lock() {
                seen.push(Received {
                    path,
                    content_type,
                    body_len: body.len(),
                });
            }
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        }
    });
    Ok((format!("http://{addr}"), seen))
}

#[test]
fn spans_and_metrics_reach_the_collector_as_otlp() {
    let (endpoint, seen) = stand_in_collector().expect("stand-in collector");
    let (tracer, meter) =
        shipsure_telemetry::providers("shipsure-test", &endpoint).expect("providers");

    tracer.tracer("test").in_span("GET /v1/me", |_| {});
    tracer.force_flush().expect("flush spans");

    meter
        .meter("test")
        .u64_counter("shipsure.test.count")
        .build()
        .add(1, &[]);
    meter.force_flush().expect("flush metrics");

    let seen = seen.lock().expect("lock").clone();
    let traces = seen
        .iter()
        .find(|r| r.path == "/v1/traces")
        .expect("a trace export");
    let metrics = seen
        .iter()
        .find(|r| r.path == "/v1/metrics")
        .expect("a metric export");
    for export in [traces, metrics] {
        assert_eq!(export.content_type, "application/x-protobuf");
        assert!(export.body_len > 0, "non-empty OTLP payload");
    }
    let _ = tracer.shutdown();
    let _ = meter.shutdown();
}

#[test]
fn an_unreachable_collector_does_not_block_or_fail_the_service() {
    // Nothing listens on this port: export fails quietly within its timeout.
    let (tracer, _meter) =
        shipsure_telemetry::providers("shipsure-test", "http://127.0.0.1:9").expect("providers");
    let started = std::time::Instant::now();
    tracer.tracer("test").in_span("work", |_| {});
    assert!(
        started.elapsed() < std::time::Duration::from_millis(200),
        "spans never wait for export"
    );
    let _ = tracer.shutdown();
}
