# 0031. Observability baseline: OpenTelemetry through a collector sidecar, alarms on AWS metrics

- Status: Accepted (owner merged PR #41, 2026-12-20)
- Date: 2026-12-20
- Deciders: owner
- Implements: brief §4 ("OpenTelemetry → CloudWatch"), `AGENTS.md` §6 Observability, Phase 0 plan M0.9
- Builds on: [0025](0025-thin-slice-cheap-environments.md) (temporary environments), [0028](0028-image-signing-cosign.md) (images by digest), [0029](0029-demo-build-one-free-account.md) and [0030](0030-account-limited-to-eu-north-1.md) (one Free plan account, eu-north-1 only)

## Context

M0.9 asks for traces, metrics and JSON logs with request ids for `api`, `worker` and `web`, exported to CloudWatch; rate, error and latency metrics; alarms that link to runbooks; one dashboard; and alerts that reach the owner. The acceptance test is a forced error whose alarm reaches the owner's address.

Facts checked on 2026-12-20:

- **AWS's current pattern for ECS** is an OpenTelemetry collector (ADOT) as a sidecar. It receives OTLP from the application and sends traces to the X-Ray OTLP endpoint (`https://xray.<region>.amazonaws.com/v1/traces`) and metrics to the CloudWatch OTLP endpoint (`https://monitoring.<region>.amazonaws.com/v1/metrics`), signed with SigV4. AWS's older ECS configuration (metrics as EMF through logs, traces through the X-Ray exporter) has been replaced in AWS's own templates. Sources: ADOT "Setting up the ADOT Collector on Amazon ECS"; CloudWatch "OTLP ingestion"; CloudWatch "Transaction Search".
- **Both endpoints exist in eu-north-1.** A SigV4-signed request from this account reached them and was refused only for missing `xray:PutTraceSegments` and `cloudwatch:PutMetricData` permissions.
- **X-Ray answers on the Free plan.** The trace segment destination is currently `XRay` (Transaction Search off).
- The OTLP traces endpoint needs **Transaction Search**: spans are stored in the `aws/spans` log group at CloudWatch Logs prices, and 1% are indexed free by default.
- OTLP metrics are queried with PromQL (CloudWatch Query Studio). AWS's pages **do not say** whether standard CloudWatch alarms can use them.
- The runtime's private subnets reach AWS services through interface endpoints. There is a NAT gateway, but only for Cognito, which has no PrivateLink endpoint.

## Decision

### Signals

| Signal | How | Where it lands |
| --- | --- | --- |
| Logs | Structured JSON on stdout, as today, with `request_id` and now also `trace_id` and `span_id`. ECS `awslogs` driver | `/shipsure/<env>/<service>` log groups (KMS, 7 days in temporary environments) |
| Traces | OpenTelemetry SDK in each service: Rust via `tracing-opentelemetry`; Next.js via its `instrumentation.ts` hook. OTLP/HTTP to the collector sidecar on `localhost:4318` | X-Ray through the OTLP endpoint, with Transaction Search |
| Application metrics | OpenTelemetry metrics through the same SDK and collector: request count and duration by route template and status class, worker messages handled and failed | CloudWatch OTLP metrics, queried with PromQL |
| Platform metrics | What AWS records anyway: ALB per target group (requests, target 5xx, response time, unhealthy hosts), SQS (dead-letter queue depth, age of oldest message), ECS (running tasks) | CloudWatch metrics, free |

Sampling: all spans are sent (traffic is tiny, and environments are temporary). The collector drops nothing; X-Ray indexes the default 1%.

### Collector sidecar

- Each Fargate task gets an `otel-collector` container: the ADOT collector image, **copied into our own ECR by digest** by the `images` job, and scanned there like our images. It is not signed by us. The digest pin is the integrity check, and the deploy refuses a reference without a digest.
- It listens only on the task's loopback, and uses the task role to sign its exports (`xray:PutTraceSegments`, `cloudwatch:PutMetricData`, scoped as narrowly as the services allow).
- Two more interface endpoints in the runtime layer, `xray` and `monitoring`, so telemetry never uses the NAT gateway.
- The collector is marked not essential: if it fails, the service keeps serving and the exports are lost. Losing telemetry must never take the product down.

### Alarms and alerts

- **Alarms use the platform metrics and log metric filters, not the OTLP metrics**, because AWS does not document alarms on OTLP metrics. Per environment:
  - `api` and `web`: target 5xx rate, p95 response time, unhealthy targets;
  - `worker`: any message in the dead-letter queue, oldest message older than 5 minutes;
  - every service: running tasks below desired;
  - every service: `ERROR` log lines (a metric filter on the log group).

  Revisit when AWS documents alarms on OTLP metrics.
- Every alarm's description carries the URL of its runbook in `docs/runbooks/` (the repository is public, so the link resolves).
- Alarms notify a new SNS topic **`shipsure-ops-alerts`** in `infra/bootstrap`, which persists across temporary environments, with an email subscription to the owner's alert address. The owner confirms it once. Security alerts stay on `shipsure-security-alerts`.
- **Forced-error drill:** `shipsure-worker alarm-check`, a one-off task that logs one `ERROR` line, run by a manual `alarm-drill` workflow. The workflow waits for the error alarm to go to `ALARM`, then back to `OK`. The owner confirms the email arrived. This is the M0.9 acceptance test. It is not part of every deploy, so the owner does not get an email per merge.

### Dashboard

One CloudWatch dashboard per environment, `shipsure-<env>`, in the runtime layer: the platform metrics above, alarm states and recent `ERROR` log lines. The Free tier covers 3 dashboards.

## Consequences

- **Cost** (temporary environments, a few hours a month): two interface endpoints at about USD 0.011 an hour each; a few MB of spans and logs; alarms are prorated by the hour, inside the free 10 for the hours they exist. Expected well under USD 1 a month. The persistent topic is free.
- Each task gets about 64 MB and a small CPU share for the sidecar. Task sizes stay at 256 CPU and 512 MB unless the first run shows memory pressure.
- **New threat-model entries:**
  - The collector holds task credentials for two write actions. It listens only on loopback, and its image is pinned by digest.
  - Telemetry could carry personal data. Spans and metrics record route templates, never raw paths, query strings, headers or bodies.
- Transaction Search is switched on account-wide in `infra/bootstrap`: the logs resource policy for X-Ray and the segment destination. This is reversible.
- **Not covered here:**
  - CloudFront access logs (Checkov skip CKV_AWS_86);
  - RDS Enhanced Monitoring and query logging (CKV_AWS_118, CKV2_AWS_30).

  They stay skipped with the same reason, now pointing to Phase 4 (production), because they cost money per hour and add little to a temporary environment. The skip reasons are updated in the M0.9 change.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| EMF metrics through the logs, plus the X-Ray exporter | AWS's own ECS templates moved away from it; the ADOT pages for these exporters are marked deprecated |
| Exporting from the services straight to the AWS endpoints | The Rust and Node OTLP exporters do not sign SigV4 requests. Signing in each service would put AWS request code outside `crates/providers` (`AGENTS.md` §5) |
| CloudWatch agent as the sidecar instead of ADOT | Also supported. ADOT is the documented ECS path and is the plain OpenTelemetry collector, which keeps the configuration portable (hard rule 7 in spirit) |
| Alarms on OTLP metrics | Not documented by AWS; the acceptance test must not depend on it |
| A third-party observability service | Adds an external processor of telemetry; the brief names CloudWatch |

## Amendment (2026-12-20, with the infrastructure change)

Found while building; the owner reviews these in the pull request that makes them:

1. **Our own minimal collector instead of AWS's ADOT image.** The ADOT collector v0.51.0 image (arm64) had **14 high-severity findings**, all fixed upstream but not in that image: Go standard library, `golang.org/x/net`, Apache Thrift, `klauspost/compress`, the collector's gRPC and HTTP config modules. The image scan blocks high findings, and weakening it is not an option. So the `collector` image is built in the `Dockerfile` with the OpenTelemetry Collector Builder v0.167.0 and Go 1.27.5, from `infra/otel-collector/builder-config.yaml`. It contains only:
   - the OTLP receiver;
   - the batch and memory-limiter processors;
   - the OTLP/HTTP exporter;
   - SigV4 auth;
   - the health check.

   It is built, scanned, signed and verified **like the platform images** (it is a fourth image in `images` and `deploy`), which is stronger than the digest pin planned above. Configuration: `infra/otel-collector/config.yaml`, loopback only.
2. **Metrics permission.** The CloudWatch OTLP endpoint authorises `cloudwatch:PutMetricData` against `arn:aws:cloudwatch:<region>:<account>:dataset/*` (seen in the probe), not a namespace. The task roles' `telemetry` policy and the runtime boundary allow exactly that resource.
3. **"Running tasks below desired"** needs Container Insights, which costs per task. Instead, `<service>-not-running` alarms when ECS reports no CPU samples for the service for 5 minutes (missing data counts as breaching).
4. **`ERROR` log line alarms** cover `api` and `worker` (JSON logs, including the collector's). The Next.js server's logs are not structured yet. It gets them with its traces.
5. **Less email (2026-12-20, after the first staging run with alarms).** That run sent about 13 emails: every new alarm emailed "OK" on its first data, and `not-running` fired before the services existed. Now:
   - alarms email only when they fire (no `ok_actions`);
   - alarms are created after the ECS services and destroyed before them;
   - `not-running` needs 15 minutes without a task;
   - `unhealthy` needs 10 minutes, because the deploy's rollback drill makes a target unhealthy for about 5 minutes on purpose.

