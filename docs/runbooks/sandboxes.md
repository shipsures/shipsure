# Builder sandboxes, the egress proxy and the preview proxy

Decisions [0034](../decisions/0034-sandboxes-on-fargate.md),
[0041](../decisions/0041-sandbox-egress-and-preview.md) and
[0043](../decisions/0043-builder-chat-checkpoints-and-undo.md) (the builder). Alarms for the two
proxies use the general sections in [`alarms.md`](alarms.md):
`service-not-running`, `server-errors`, `unhealthy-targets` and
`error-log-lines`.

## What runs where

| Piece | Where | Log group |
| --- | --- | --- |
| Sandboxes, one per builder session | ECS cluster `shipsure-<env>-sandbox`, sandbox subnets (no route out), no task role | `/shipsure/<env>/sandbox` |
| Egress proxy | service `egress-proxy` in the platform cluster, sandbox VPC public subnets, behind an internal network load balancer on 3128 | `/shipsure/<env>/egress-proxy` |
| Preview proxy | service `preview-proxy` in the platform cluster, behind the preview load balancer and its own CloudFront distribution | `/shipsure/<env>/preview-proxy` |
| Reaper | inside the worker, every 30 seconds | `/shipsure/<env>/worker` |
| Deploy probe | task definition `shipsure-<env>-sandbox-check` | `/shipsure/<env>/sandbox-check` |

The dashboard `shipsure-<env>` has a "Sandboxes" table: sessions started and
ended, `sandbox_ready_seconds`, and egress refusals.

## A tester's preview does not start

1. Find the session id (`ses_…`) in the builder or the worker log.
2. **Worker log:**
   - `sandbox started`: the task was created;
   - `sandbox running` with `sandbox_ready_seconds`: ECS reports it running.
   - A start job that keeps failing ends in the dead-letter queue (alarm `worker-dead-letters`). The usual causes:
     - the GitHub App key is missing ([`github-app.md`](github-app.md));
     - Fargate has no capacity (retry later).
3. **Sandbox log**, stream `sandbox/sandbox/<task id>`: one JSON line per step, each with the seconds since start. In order:
   1. `database ready`;
   2. `repository cloned`;
   3. `backend built`, with `compiled` (how many crates were compiled rather than taken from the image's cache) and `compiled_crates` (the first eight). Normally only `app` is compiled. More means the cache no longer matches the session's build settings, and the start is slow;
   4. `preview ready`.

   A build failure prints the last 40 lines of the build log.
4. A session that is not running after 15 minutes is ended as `failed` (`start-timeout`).

## A sandbox cannot reach a registry

The egress proxy logs each refusal as `"verdict":"refused"`, with the host.

- **Hosts on the list** are refused when they resolve to a non-public address.
- **Hosts not on the list** are refused by design. To add one:
  - change `local.egress_allow_hosts` in `infra/modules/platform-runtime/sandbox.tf`; DNS Firewall uses the same list;
  - write a decision note and get the owner's approval, because it widens what customer code can reach.

## The builder: the preview frame stays empty or undo does not show

The builder page frames the preview from the preview's own origin (0043 §4).

1. **The frame shows a browser error ("refused to connect").**
   - The preview proxy's `BUILDER_ORIGIN` must be the platform's public URL.
   - The web task's `PREVIEW_ORIGIN` must be the preview URL.
   - Check both in the task definitions: `aws ecs describe-task-definition --task-definition shipsure-<env>-preview-proxy`, and the same for `-web`.
2. **The frame shows "Öppna förhandsvisningen från byggaren igen".** The partitioned preview cookie is missing: the entry link expired, or the browser blocks partitioned cookies. Reload the builder page; it fetches a new link.
3. **An undo is listed but the preview shows the old state.**
   - The worker logs `checkpoint undone`.
   - The agent runner in the sandbox brings the branch up to date every 10 seconds while idle, and before each request, and logs `branch brought up to date` in `/shipsure/<env>/sandbox`. It fetches GitHub tokens through the model proxy (decision 0045 §3), so they no longer expire with the sandbox.
   - `model proxy unavailable` in the sandbox log: see [`model-proxy.md`](model-proxy.md).
4. **An undo is not listed at all.** Look for `checkpoint.undo` messages in the dead-letter queue (see [`alarms.md`](alarms.md)) and the worker's `GitHub` errors. A branch update GitHub refuses (422) means the branch moved in the meantime; the message is retried.
5. **Chat refuses a message as "a key or password".** This is the key check (TM-006); the worker log shows only the kind, for example `kind=high-entropy`. A false alarm on ordinary text is a bug in `crates/domain/src/secrets.rs`: add the text to its tests.

The deploy's browser test seeds its checkpoint with `scripts/e2e-checkpoint-seed.sh`, a one-off worker task. It refuses every repository that is not a browser test's (`e2e-…`). The deploy prints every sandbox's start time in the "Sandbox start times" step.

## Stop every sandbox now

The reaper stops sandboxes after 15 idle minutes or 4 hours. To stop all of them at once:

```bash
cluster=shipsure-staging-sandbox
for t in $(aws ecs list-tasks --cluster "$cluster" --query 'taskArns[]' --output text); do
  aws ecs stop-task --cluster "$cluster" --task "$t" --reason operator-stop > /dev/null
done
```

The reaper then marks their sessions `failed` (`sandbox-stopped`). Destroying the environment also stops every sandbox.

## Test repositories

- The deploy's browser test creates projects named `E2E …`.
- After the test, `scripts/runtime-github-cleanup.sh` deletes the environment's repositories that are tagged `shipsure-<env>` and whose names start with `e2e-`.
- If a run was cancelled before the clean-up, the next run's clean-up deletes them.
