# 2026-12-26 — fix/eval-agent-model-var

## Done

- **The first `eval=agent` run (52000583702) stopped before its first case:** `tofu apply -var agent_model=…` failed with "Value for undeclared variable". The variable lived only in the `platform-runtime` module; the root layer `infra/platform/runtime` never declared it, and the restore step failed the same way.
- **Fix:**
  - the root layer declares `agent_model` (default null) and passes it to the module;
  - the module's `agent_model` is `nullable = false`, so null keeps the one default (Qwen3 Coder 480B). The default and its allowed list stay in one place.
- **Found in the staging logs after that run:**
  - **The web service was never healthy on ECS.** Fargate sets `HOSTNAME` to the task's own name, so the Next.js server listened only on that address and the container health check on `127.0.0.1:3000` always failed. ECS replaced the task three times, and the circuit breaker marked the first rollout `FAILED`. A first rollout has nothing to roll back to, so the last task kept serving through the load balancer, and `aws ecs wait services-stable` and the smoke test passed. Fix: the web task sets `HOSTNAME=0.0.0.0`, as the image intends.
  - **New deploy step "Services stayed healthy"** (`scripts/runtime-health-check.sh`), after the browser tests and before the rollback drill: every service's primary rollout is `COMPLETED`, and no running container is `UNHEALTHY`. Run against live staging, it fails on exactly this: `web: rollout FAILED`, `web: container web unhealthy`.
  - **The egress proxy logged "egress refused, bad-request" twice every ten seconds:** the network load balancer's TCP health checks open a connection and send nothing. The target group now checks `GET /healthz` over HTTP, which the proxy already answers: a check that the proxy answers, not only that the port is open.
  - The other warnings were expected: the browser tests' deliberate refusals (key-like text, previews without a token, the model proxy without a credential), the builder polling while a sandbox starts, the worker's database retries before the migration ran, and one GitHub 422 that its retry fixed.
- **What the failed run left:** the deploy, its checks and the four browser tests passed. Because the restore step failed, the environment's expiry stayed at the six-hour eval value (06:36 UTC on 2026-12-27), so the reaper removes it then.

## Checked

- `tofu fmt` and `tofu validate` pass on the root runtime layer; `bash -n` passes on the new script, and the script was run against live staging with the read-only role.
- **Not run:** the suite itself. The next `eval=agent` deploy is its test.

## Next

- A staging deploy with `eval=agent` and `keep_hours=2`, then spike S1 (`eval=all`).
