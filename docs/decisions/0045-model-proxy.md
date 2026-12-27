# 0045. The model proxy: where it runs, how sandboxes reach it, the session credential and the budgets (M1.8)

- Status: Accepted (PR #76, merged 2026-12-24 under the owner's standing instruction to merge when every check passes)
- Date: 2026-12-24
- Deciders: owner
- Builds on: 0033 (models on Bedrock, a hard monthly cap), 0035 (`usage_events`), 0041 (sandboxes, the egress proxy), 0043 (chat and checkpoints), 0044 (the runner)
- Amends:
  - decision 0041 §2: the egress allow-list gains the model proxy's host name;
  - decision 0041, "Token exposure": the GitHub token is fetched through the model proxy and refreshed, no longer passed at start (this also closes 0043 §3's one-hour limit);
  - decision 0033 §3: the GitHub App's key is still read only by the worker. The model proxy asks the worker for a token;
  - `docs/plan/08-builder-chat-agent-and-build-sandbox.md`: "the platform proxy, which adds the API key" becomes "which calls Bedrock with its own role" (there is no key).

## Context

Phase 1's plan (M1.8) asks for:
- a model proxy that calls Bedrock with its own IAM role, limited to the allowed models in `eu-north-1`;
- a per-session proxy credential for sandboxes (TM-015);
- redaction before every model call and before logging (TM-006);
- token metering per session, a budget per request and per period, and a hard monthly cap across the platform, starting at USD 5 (TM-025, 0033).

The constraints:
- **Sandboxes have no route to the platform.** They run in their own VPC with no route out, and reach the outside only through the egress proxy, which accepts `CONNECT host:443` for host names on its allow-list and only public addresses (0041).
- **Metering needs the database.** `usage_events` and the session's state live in RDS, in the platform VPC.

Standard on-demand prices in `eu-north-1`, from the AWS Price List API on 2026-12-24:

| Model | Input, USD per million tokens | Output, USD per million tokens |
| --- | --- | --- |
| Qwen3 Coder 480B | 0.45 | 1.80 |
| Mistral Devstral 2 | 0.48 | 2.40 |
| DeepSeek V3.2 | 0.74 | 2.22 |
| Kimi K2.5 | 0.72 | 3.60 |
| GLM-5 | 1.20 | 3.84 |

A typical agent step of 20,000 input and 1,000 output tokens costs about USD 0.01 on Qwen3 Coder, so USD 5 buys roughly 450 steps.

Billing was checked on 2026-12-24: the test calls of 2026-12-21 cost USD 0.00075, the AWS credits covered all of it, and no Marketplace charge appeared.

## Decision

### 1. Where it runs

- **`apps/model-proxy`**, an Actix service in the platform VPC's private subnets, like the API. It has its own ECS service and its own task role.
  - Bedrock access stays out of the API's and worker's roles.
  - The proxy can read the session and write usage in the database.
- **It calls Bedrock** through `crates/providers/aws` (a new `Models` trait), via a `bedrock-runtime` interface endpoint in one zone, like the other endpoints (0025). It uses the Converse and ConverseStream operations.
- **Its task role** may call only `bedrock:InvokeModel` and `bedrock:InvokeModelWithResponseStream` on the foundation-model ARNs of the allowed models in `eu-north-1`. Under the runtime permissions boundary, the deploy checks with the IAM policy simulator that another model or another region is denied.
- **Allowed models to start:** the three candidates of 0033 (Qwen3 Coder 480B, Mistral Devstral 2, and DeepSeek V3.2). The configured model starts as Qwen3 Coder 480B, the cheapest of them. M1.9's evaluation chooses the model in its own note.
- **Size and cost:** one task of 0.25 vCPU and 0.5 GB on ARM64, plus the endpoint. That is about USD 0.02 an hour while an environment is up. Both are destroyed with it.

### 2. How sandboxes reach it

- **Its own CloudFront distribution**, with its own `*.cloudfront.net` name and AWS's certificate, so the connection is TLS from the sandbox to CloudFront.
  - The distribution uses the existing VPC origin to the platform's internal load balancer.
  - A listener rule sends the distribution's host name to the model proxy's target group, and only that name. The model proxy refuses any other host.
  - The environment's web ACL is attached, with a rate rule.
- **The egress allow-list and the DNS firewall gain exactly that host name.** A sandbox reaches it as `CONNECT <model host>:443` through the egress proxy, like any allowed host.
- **The proxy is reachable from the internet, but every route needs a valid session credential.** This mirrors the preview proxy. The alternative of a private path from the sandbox VPC would need a private certificate authority (about USD 400 a month) or plain HTTP inside AWS.

### 3. The session credential (TM-015)

- **Issued by the worker** when it starts a sandbox: an HMAC-SHA256 token with key `shipsure-<env>-model-key` in Secrets Manager, readable by the worker and the model proxy only.
  - It holds the session, the workspace and an expiry of 4 hours and 10 minutes, the sandbox's own limit.
  - It is passed as a task environment override (`MODEL_TOKEN`). That has the same exposure as the GitHub token today: `ecs:DescribeTasks` shows it, and only the worker, the preview proxy and the deploy and read-only roles can describe tasks (accepted in 0041).
- **Checked on every request:** signature, expiry, and that the session is still `starting` or `running` in the database. A stopped session's credential stops working at once.
- **The GitHub token comes through the proxy.**
  - `start.sh` asks for it at start (`POST /v1/session/git-token`), and again before it expires.
  - The model proxy forwards the verified request to the worker through a second listener of the platform's internal load balancer (port 8081, `POST /internal/git-token` only). CloudFront's VPC origin uses port 80 only, and the load balancer's security group lets only the model proxy's security group reach 8081. The worker checks the credential again and mints a token for that one repository, contents only, under an hour. The worker had no address of its own; the listener costs nothing extra.
  - The runner reuses a token until the worker's `use_for_seconds` (50 minutes) runs out, because GitHub limits how many tokens an installation may create.
  - The App's key never leaves the worker, and the token is no longer in the task's environment.

### 4. Routes

All routes need the session credential as a bearer token. Bodies are at most 1 MB.

| Route | Purpose |
| --- | --- |
| `POST /v1/bedrock/model/agent/converse` and `…/converse-stream` | The model call, in Bedrock's own format, so the AI SDK's Bedrock provider works unchanged (0044). The alias `agent` maps to the configured model; any other id gets 404 |
| `GET /v1/session/messages?after=` | The customer's messages, for the runner |
| `POST /v1/session/messages` | The agent's reply. Key-like text is removed before it is stored (§5), not refused: a refusal would leave the customer without an answer |
| `POST /v1/session/checkpoints` | A pushed commit with its two summaries. The worker checks that the commit is the branch head before recording it |
| `POST /v1/session/git-token` | See §3 |
| `POST /v1/session/activity` | *(Added by [0052](0052-builder-shows-agent-activity.md).)* What the agent is doing now, one of five fixed kinds |

### 5. Redaction (TM-006)

- **Before forwarding**, every text block (system, messages, tool input and tool results) passes through `shipsure_domain::secrets`. A key-like match is replaced with `[nyckel borttagen]`, and the kind of key is counted in a metric.
- **The model's answer is checked the same way** before it is stored as a message: key-like text is replaced with the same marker. Checkpoint summaries with key-like text are refused (400), so the runner writes them again.
- **Tool-call ids** that look like a key are replaced by a stable id derived from them (`tooluse_r` and 24 hexadecimal characters of their SHA-256), the same in the call and its result, so the model can still pair them.
- **Only text, tool calls, tool results and reasoning are accepted.** Images, documents and video are refused (binary data cannot be checked for keys), and so are request fields the runner does not need (guardrail and prompt-management references).
- **Logs** hold the session and workspace ids, model, token counts, cost, latency and outcome. Never content.

### 6. Metering and budgets (TM-025)

- **One `usage_events` row per model call:** kind `model.input_tokens` or `model.output_tokens`, the quantity and the cost in USD, from a price table in the proxy's settings.
  - A new nullable `session_id` column links the row to the session (expand-only).
  - The deploy compares the price table with the AWS Price List API and fails if a price differs.
- **Limits.** These are settings, and the owner can change them:

  | Limit | Start value |
  | --- | --- |
  | Per request: output tokens (`maxTokens` is capped) | 8,192 *(Amended by [0051](0051-agent-answers-under-the-idle-limit.md): 4,096)* |
  | Per request: input | 400 KB of text, about 100,000 tokens |
  | Per session | USD 1.00 |
  | Per workspace, per calendar month | USD 2.00 |
  | **The whole platform, per calendar month (hard cap, 0033)** | **USD 5.00** |

- **Before each call** the proxy checks all three sums against the call's worst case (its input plus the output cap).
  - The platform sum comes from a `SECURITY DEFINER` function that returns only a number, so row-level security stays on for everything else.
  - Several calls in flight can together pass a limit by at most their own worst cases, about USD 0.06 each. That is accepted for testers.
- **Fail closed:** if the database or the price table cannot be read, the call is refused.
- **An exhausted budget** answers 429 with `urn:shipsure:problem:model-budget-exhausted` and which limit was reached. The runner stops and tells the customer in plain Swedish (or English) that AI work is paused, and whether it resumes in a new session or next month.
- **An alarm emails the owner** when the platform's monthly spend passes 80 % of the cap. The proxy logs the month's spend on every budget check, and a log metric filter turns it into the alarm's metric (AWS does not document alarms on OTLP metrics, 0031). Model spend also shows in the AWS budget alerts.
- **Usage that Bedrock did not report**, for example when the caller went away mid-stream, is recorded at the call's worst case: Bedrock may have billed it.

### 8. Streaming and time limits (added while building)

- The runner streams every call (ConverseStream). CloudFront waits at most 60 seconds for an origin and the load balancer's idle limit was 30 seconds, while a long answer takes longer; a stream keeps bytes flowing.
- The model distribution's origin read and keep-alive timeouts are 60 seconds, and the platform load balancer's idle timeout is raised from 30 to 60 seconds.

### 7. Operations

- Logs, metrics and traces as for every service (calls, tokens, cost, refusals by reason, Bedrock errors).
- An alarm on Bedrock errors, a dashboard entry and `docs/runbooks/model-proxy.md`.
- The proxy holds no state of its own: it reads and writes the database only.

## Consequences

- The sandbox holds two short-lived, session-bound credentials (model proxy, GitHub) and no AWS credentials.
- Spend cannot pass the cap by more than a few cents, and a failure to check it refuses the call.
- One more service and one more CloudFront distribution in each environment, both destroyed with it.
- Live reload over WebSockets for the preview (0043) is independent of this note and lands in the same milestone.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| The model proxy inside the egress proxy, in the sandbox VPC | No database there, so no metering or session check without a new path into the platform VPC |
| The model calls through the API service | The API's role would gain Bedrock, and a sandbox would reach the customer API's host |
| A private path with a private certificate | A private certificate authority costs about USD 400 a month |
| Bedrock API keys in the sandbox | A key with Bedrock access inside untrusted code. That breaks TM-015 and the "no model key" rule of 0033 |
| Strict reservations in the database before each call | More code and locking for an overshoot of a few cents at tester scale. It can come with real customers (Phase 4) |
