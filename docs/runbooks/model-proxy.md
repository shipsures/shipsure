# Runbook: the model proxy and the agent

- Decisions [0044](../decisions/0044-agent-framework-ai-sdk.md) (the agent runner) and [0045](../decisions/0045-model-proxy.md) (the model proxy). Code: `apps/model-proxy`, `apps/agent-runner`, `crates/providers/aws/src/bedrock.rs`. Infrastructure: `infra/modules/platform-runtime` (`compute.tf`, `edge.tf`).
- Logs: `/shipsure/<env>/model-proxy` (calls, usage, refusals; never content) and `/shipsure/<env>/sandbox` (the runner's lines carry `"component":"agent-runner"`). Dashboard: "Model calls: tokens, cost, refusals".
- Alarms: `model-proxy-5xx`, `-unhealthy`, `-not-running`, `-errors`, `model-spend-80-percent` and `model-bedrock-errors` ([`alarms.md`](alarms.md)).

## How a model call travels

1. The runner in the sandbox calls `https://<model host>/v1/bedrock/model/agent/converse-stream` through the egress proxy, with the session's credential (`MODEL_TOKEN`) as a bearer token.
2. CloudFront (the model distribution) → the internal load balancer (host rule, priority 5) → the model proxy.
3. The proxy checks the host, the credential and that the session is still starting or running; checks the request's shape, removes key-like text, caps `maxTokens`; checks the three budgets against the call's worst case; then calls Bedrock with its own role through the `bedrock-runtime` endpoint and streams the answer back.
4. After the answer it records usage in `usage_events` (the worst case when Bedrock reported none, or when the caller went away).

Git tokens: the sandbox asks `POST /v1/session/git-token`; the proxy forwards it to the worker through the load balancer's internal listener (port 8081), and the worker checks the credential again and mints a token for that repository only.

## The agent does not answer

1. **Sandbox log, runner lines.** `agent runner ready` must appear after `preview ready`. `missing setting …` means the task definition lacks `MODEL_PROXY_URL` or the worker did not pass `MODEL_TOKEN`.
2. **`model proxy unavailable`** in the runner's lines:
   - Is the host on the egress allow-list? The egress proxy logs `verdict=refused` with the host.
   - Does `https://<model host>/healthz` answer 200? (`model_url` in the deploy's outputs.)
3. **The proxy's log:**
   - `session check failed` or `spend check failed`: the database did not answer; every call is refused (fail closed).
   - `model call failed`: Bedrock could not be reached or refused. `AccessDeniedException` means the task role or the runtime boundary lacks the model: the deploy's "Model proxy check" shows which.
   - `model budget exhausted` with `limit`: see below.
4. **The runner stopped itself:** `agent stopped` with `reason` `steps` (60 tool steps, decision 0048), `repeated-call` or `repeated-failure`. The customer got a plain question; this is expected behaviour.
5. **A checkpoint is missing:** the worker logs `reported checkpoint is not the branch head; not recorded` when the pushed commit was not the head when it checked. The change is still on the branch.

## AI work is paused (budgets)

The proxy answers `429 urn:shipsure:problem:model-budget-exhausted` with `limit`:

| `limit` | What it means | What happens next |
| --- | --- | --- |
| `session` | This session used USD 1 | A new session starts with a fresh session budget |
| `workspace` | The workspace used USD 2 this calendar month | It resumes on the 1st (UTC) |
| `platform` | The platform used the hard cap, USD 5, this month | Every call is refused until the 1st |

Changing a limit is the owner's decision: `model_budgets` in `infra/modules/platform-runtime/variables.tf`, then a deploy. Record the decision in a note.

## Prices

The deploy's "Model proxy check" compares `models` in `infra/modules/platform-runtime/variables.tf` with the AWS Price List and fails on any difference. When AWS changes a price, update the table (and `scripts/check-model-prices.py` if a usage type was renamed), and say so in the pull request.

## Switching the agent's model

`agent_model` must be one of the allowed models (`models`), all of which the role and the runtime boundary allow. M1.9's evaluation chooses the model in its own decision note. Adding a model needs: its price in `models`, its id in `local.allowed_models` in `infra/modules/deploy-role/main.tf` (then `bootstrap-apply`, owner approval), and its usage type in `scripts/check-model-prices.py`.

## Rotating the model key

The key is generated on every deploy (`random_password.model_key`): every environment run has a new one, and credentials from an earlier run are useless. To end every running session's credential now, stop the sessions ([`sandboxes.md`](sandboxes.md), "Stop every sandbox now"): a stopped session's credential is refused at once.
