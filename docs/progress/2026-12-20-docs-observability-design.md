# M0.9 design: observability baseline (decision 0031, proposed)

**Done**
- Decision [0031](../decisions/0031-observability-baseline.md), proposed. Code waits until the owner accepts it by merging.
- Facts checked first:
  - AWS's ADOT and CloudWatch pages: the ECS pattern is now a collector sidecar sending to the X-Ray and CloudWatch OTLP endpoints;
  - a SigV4-signed probe from this account: both endpoints exist in eu-north-1 and refuse only for missing permissions;
  - X-Ray answers on the Free plan;
  - AWS does not document alarms on OTLP metrics, so alarms use ALB, SQS and ECS metrics and log metric filters.
- Phase 0 plan: M0.9 points at the decision.
- Decision index: 0030 marked Accepted (it was merged in #33 but still listed as Proposed); 0031 added.

**Next (after the owner accepts 0031), in separate pull requests**
1. Rust services: OpenTelemetry traces and metrics, with trace ids in the logs; tests.
2. Infrastructure:
   - the collector sidecar, copied into ECR by digest;
   - the `xray` and `monitoring` interface endpoints;
   - alarms with runbook links, and the dashboard;
   - `shipsure-ops-alerts` and Transaction Search in bootstrap;
   - threat model entries.
3. Web (Next.js) traces.
4. `alarm-check` and the `alarm-drill` workflow, then the drill itself (M0.9 acceptance).
