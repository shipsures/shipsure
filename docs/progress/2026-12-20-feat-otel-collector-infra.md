# M0.9 step 2: collector sidecar, alarms, dashboard, alert topic (decision 0031)

**Done**
- **Collector image built by us.** AWS's ADOT collector v0.51.0 had 14 fixable high-severity findings (grype, 2026-12-20), which the image scan blocks. The `Dockerfile` target `collector` builds a minimal collector with the OpenTelemetry Collector Builder v0.167.0 on Go 1.27.5, from `infra/otel-collector/builder-config.yaml`: OTLP receiver, batch, memory limiter, OTLP/HTTP exporter, SigV4 auth and health check. It runs on distroless static as non-root. It is the fourth image in `ci.yml` (build, SBOM, scan) and `deploy.yml` (push by digest, cosign signing, verification at deploy). The runtime settings and the dev registry (`shipsure-collector`) know it. Decision 0031 has an amendment saying so.
- **Sidecar:** `api`, `worker` and `web` tasks get a non-essential `collector` container, which listens on loopback only. The services get `OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318`. The migration task gets no sidecar.
- **Permissions:**
  - the task roles' `telemetry` policy allows `xray:PutTraceSegments`, `xray:PutTelemetryRecords` and `cloudwatch:PutMetricData` on `dataset/*`;
  - the runtime boundary (`infra/modules/deploy-role`) adds `WriteOtlpMetrics` for that dataset resource;
  - the runtime VPC gets `xray` and `monitoring` interface endpoints.
- **Alarms** (`infra/modules/platform-runtime/observability.tf`), 13 per environment, each with a runbook link and actions to `shipsure-ops-alerts`:
  - `api` and `web`: 5xx, p95 latency, unhealthy targets;
  - `api`, `web` and `worker`: not running (no ECS CPU samples);
  - `worker`: dead letters, backlog;
  - `api` and `worker`: `ERROR` log lines (metric filters, one metric per service).
- **Dashboard** `shipsure-<env>`: alarm states, requests, 5xx, p95, the job queue, recent `ERROR` lines.
- **Bootstrap** (`infra/bootstrap/observability.tf`): the SNS topic `shipsure-ops-alerts` with the owner's email (one confirmation); Transaction Search (logs resource policy for X-Ray, segment destination `CloudWatchLogs`).
- `docs/runbooks/alarms.md`, one section per alarm, and the runbook index.
- Threat model: TM-045 (collector supply chain and credentials) and TM-046 (personal data in telemetry).
- Checkov skips for CloudFront access logs, RDS Enhanced Monitoring and query logging now point to Phase 4 (decision 0031), not M0.9.

**Verified**
- `tofu validate`: bootstrap, platform base, platform runtime. `tofu fmt`.
- A provider-free OpenTofu test of the alarm map (mixed dimension shapes, `for_each`): plans.
- Found and fixed before review: the error metric filter emitted no dimensions while the alarm watched a `service` dimension, so it would never have fired.
- Not run locally: the collector image build and Checkov. Docker on this machine failed after the disk filled up. CI's `images` and `iac` jobs run both on this pull request.

**After the merge (order)**
1. The owner approves `bootstrap-apply`, then confirms the "AWS Notification - Subscription Confirmation" email for `shipsure-ops-alerts`.
2. `platform-base` creates the `shipsure-collector` repository in the dev registry, automatically.
3. The automatic staging run then deploys with the sidecar. Check: the collector streams in the logs, and traces in CloudWatch → Traces.

**Next**
- Web (Next.js) traces and structured logs.
- `alarm-check` and the `alarm-drill` workflow: the M0.9 acceptance test.
