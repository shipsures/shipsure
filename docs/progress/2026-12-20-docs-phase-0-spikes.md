# M0.6: spikes S2 and S3 run; findings written

**Done** (owner approved creating and deleting the spike resources, 2026-12-20)
- **S2, AgentCore Runtime in `eu-north-1`:**
  - available; runtime create to `READY` in 210 s;
  - a new session gets its own pre-warmed instance in about 1.4 s; calls within a session take 0.1–0.2 s;
  - about USD 0.22–0.32 an hour per busy 2 vCPU / 4 GB preview (AWS Price List);
  - torn down; verified empty.
- **S3, the worker applies and destroys per-app stacks:**
  - 61–82 s per apply and about 160 s per destroy, as a per-app **tagged session**;
  - cross-app changes, reading another app's secret, deleting the shared load balancer and roles outside the app's path were all refused;
  - nothing billable left (verified per service; the tagging API lags behind deletions).
  - Found on the way: IAM propagation delay; tag conditions need the "created with the tag" form for child resources such as security group rules.
- `docs/phases/phase-0-spikes.md` with method, numbers, what was not measured and why, and recommendations for Phase 1 (AgentCore in `VPC` mode) and Phase 2 (per-app session tags).
- Report updated: M0.6 done (S1 deferred, 0032); the spike gate statement done.
- Decision 0014's open AgentCore check closed: the `AGENTS.md` facts table, the decision index, the owner-decision table.
- Spike code is on `spike/s2-agentcore` and `spike/s3-worker-stack` (never merged, as the plan says). Local state and logs were git-ignored and not committed.

**Cost**
- Well under USD 1 from the credits: AgentCore for a few minutes; the load balancer and three small tasks for about an hour.
