# M0.9 step 1: OpenTelemetry in the Rust services (decision 0031)

**Done**
- Decision 0031 marked Accepted (owner merged #41).
- `crates/telemetry`:
  - `init` keeps the JSON logs. When `OTEL_EXPORTER_OTLP_ENDPOINT` is set, it also exports traces and metrics over OTLP/HTTP (protobuf), meant for the collector sidecar on the task's loopback. Without it nothing changes, for local runs and tests.
  - Batch export with a 5-second deadline; metrics every 30 seconds. The returned guard flushes on shutdown.
  - `metrics`: `http.server.request.duration` (seconds) labelled with the method, **route template**, status code and status class; worker counters `shipsure.worker.messages{outcome}` and `shipsure.worker.outbox.relayed`.
- `api`: a middleware records request duration by matched route template (`unmatched` for unknown paths). `tracing-actix-web` with `opentelemetry_0_33` puts the trace id on each request's root span, so it appears in the JSON logs, and accepts an incoming `traceparent` (from the web server).
- `worker`: counts relayed rows and handled, duplicate and failed messages.
- New dependencies, pinned:
  - `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp` 0.33.1;
  - `tracing-opentelemetry` 0.34.0.

  All are actively maintained (releases September–October 2026). The exporter uses the workspace's `reqwest` 0.13, so there is no second HTTP stack.

**Verified**
- `crates/telemetry/tests/export.rs`, with a stand-in collector:
  - a span reaches `/v1/traces` and a metric reaches `/v1/metrics`, as non-empty `application/x-protobuf`;
  - with no collector listening, recording a span does not wait.
- `apps/api/tests/metrics.rs`: metrics hold `/healthz`, `/v1/me` (without the query string), `unmatched` and `4xx`, and never the query value, the workspace id or `q=`. Mutation check: recording the raw path instead of the template fails this test.
- `cargo clippy --all-targets -D warnings` (telemetry, api, worker); `cargo test` for telemetry and api (including the PostgreSQL tests); `cargo deny check`: advisories, bans, licences and sources ok; `cargo audit`: no findings.
- `cargo deny` warns about four new duplicate crates (`rand`, `rand_core`, `getrandom`, `r-efi`): the OpenTelemetry SDK uses a newer `rand`. Warnings only, as for the ten existing duplicates.

**Not yet**
- The services export only once the collector sidecar runs (next pull request: the sidecar, the `xray` and `monitoring` endpoints, alarms, the dashboard, `shipsure-ops-alerts`).
- Web (Next.js) traces, and trace propagation through SQS messages.
