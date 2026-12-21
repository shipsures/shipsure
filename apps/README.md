# apps

Deployable services. Each joins the workspace in the milestone that gives it real code; no empty stubs are merged.

| App | Language | What it is | Arrives |
| --- | --- | --- | --- |
| `api/` | Rust, Actix Web | Control-plane API under `/v1`, OpenAPI via utoipa, `/healthz` and `/readyz` | M0.8 thin slice |
| `worker/` | Rust | Job workers fed by SQS: builds, gate checks, deploys | M0.8 thin slice |
| `web/` | Next.js, strict TypeScript | Builder, dashboard and reviewer portal; Swedish first. Holds no tokens: pages call the API server-side with the session cookie (decision 0027) | M0.8 thin slice |
| `agent-runner/` | TypeScript, model-neutral agent framework (decision 0033) | Runs **only inside build sandboxes**, never in the control plane | Phase 1 |
