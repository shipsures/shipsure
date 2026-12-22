# Phase 1 plan: Walking skeleton

- Status: **Approved by the owner 2026-12-21** (PR #54).
- Source of scope and gate: `docs/plan/19-build-roadmap.md`, Phase 1.
- Decisions this plan rests on:
  - [0029](../decisions/0029-demo-build-one-free-account.md): one Free plan account;
  - [0032](../decisions/0032-phase-0-deferrals.md): S1 and the alert proofs move here;
  - [0033](../decisions/0033-phase-1-free-build.md) (Accepted, PR #54): a model-neutral agent on Bedrock, testers-only sandboxes, app repositories in their own organisation.
- Threat model: v1 (`docs/threat-model/`, updated in the same pull request). New threats: TM-047 to TM-054. Updated: TM-005, TM-011.
- Goal: a customer can create a project, describe a change and see it in a live preview.

## The constraint that shapes this plan

The owner wants the build to stay free for now (0033).
- Claude is not available for free: Bedrock refuses it on this account (tested 2026-12-21), and the cloud trials exclude it.
- The agent is therefore **model-neutral**. It uses models on Amazon Bedrock that answer on this account in `eu-north-1`, paid by the AWS credits.
- The evaluation suite chooses the model (M1.9).
- Model spend has a hard monthly cap, starting at USD 5, within the AWS budget.

## Owner inputs

| # | Question | Answer | Blocks |
| --- | --- | --- | --- |
| Q10 | Model and token budget for the agent, S1 and the evaluation suite | Models on Bedrock paid by the AWS credits; the model proxy's hard cap starts at USD 5 a month (0033). The owner can change the cap | M1.8, M1.9 |
| Q11 | Where sandboxes run in Phase 1 | The one account, owner and invited testers only (0033) | M1.6 |
| Q12 | Where app repositories live | A separate GitHub organisation, working name `shipsures-apps` (0033). The owner creates it and the platform GitHub App | M1.5 |
| Q13 | Previews share one origin until the domain is bought (TM-011) | Proposed: accept for testers only, closed before the private beta (0033). **Owner confirms by approving this plan** | M1.6 |
| — | Root MFA (Phase 0 owner item) | Open | Nothing in Phase 1; asked again in every report |

## Budget

On the AWS credits (decision 0029, USD 15 a month), estimated before each milestone that adds a paid resource. Every new resource is ephemeral like staging, or up only while dev is in use.

| New resource | When it costs | Rough cost |
| --- | --- | --- |
| AgentCore sessions (or Fargate fallback) | Only while a sandbox runs | About USD 0.22–0.32 per busy hour at 2 vCPU and 4 GB (S2); idle wait not charged |
| Egress proxy (one small Fargate task with a public address) | While dev or staging is up | About USD 0.015 an hour |
| A second CloudFront distribution for previews | Per request | Within the free allowance at tester volume |
| GitHub organisation for apps | — | Free plan |
| Model tokens (Bedrock, on the credits) | Per call, metered by the model proxy | Hard cap USD 5 a month to start (0033) |

## Milestones

Estimate: the roadmap says 4 to 6 weeks for the whole phase. M1.0 to M1.7 is about 4 weeks; M1.8 and M1.9 about 1.5 weeks.

| ID | Milestone | Depends on | Estimate |
| --- | --- | --- | --- |
| M1.0 | Carry-overs and checks | — | 1–2 days |
| M1.1 | Control-plane data model under row-level security | — | 3–4 days |
| M1.2 | Sign-in to a workspace (invite-only) | M1.1 | 3 days |
| M1.3 | Three templates and the `local` SDK | — | 4–5 days |
| M1.4 | Stack recommendation at project creation | M1.1, M1.3 | 2 days |
| M1.5 | Platform GitHub App: a repository per project | M1.1, M1.3, Q12 | 3 days |
| M1.6 | Sandbox, egress allow-list and authenticated preview | M1.0, M1.5 | 5–6 days |
| M1.7 | Builder interface (Swedish first) with checkpoints and undo | M1.2, M1.6 | 4–5 days |
| M1.8 | Model proxy and the agent in the sandbox | M1.6, M1.7 | 4–5 days |
| M1.9 | Spike S1 and the evaluation suite | M1.8 | 3 days |
| M1.10 | Phase report | all | 1 day |

M1.3 can run alongside M1.1 and M1.2.

---

### M1.0 Carry-overs and checks

Deliverables
- **Alert-rule proofs (0032).**
  - The agent proves the security-group and KMS rules alone, with a throwaway resource deleted afterwards.
  - Then a guided run with the owner for root sign-in, sign-in without MFA, IAM change outside CI, trail or Config stopped.
  - Each proof is recorded with the email it produced.
- **AgentCore on the Free plan.** Check in Billing whether spike S2's usage was covered by the credits: AWS's Free Tier page lists AgentCore as "Paid plan exclusive". If it is not covered or not allowed, sandboxes use the Fargate fallback (a decision note before M1.6).
- **AgentCore `VPC` network mode**, in a throwaway VPC:
  - how the image is pulled;
  - whether outbound traffic can be forced through the egress proxy;
  - what it costs.

  This answers what S2 left open.

Acceptance
- Every alert rule in `infra/bootstrap/alerts.tf` has a recorded proof, or a written reason with the owner's approval.
- The sandbox runtime (AgentCore `VPC` mode or Fargate) is chosen in a decision note with measured facts.

### M1.1 Control-plane data model under row-level security

Deliverables (plan section 16; `crates/db`, `crates/domain`)
- **Tables:**
  - migrations for `workspaces`, `users`, `memberships`, `invitations`, `projects`, `sessions` (builder sessions; the sign-in table is renamed if needed so the two are not confused), `messages`, `usage_events` and `audit_events`;
  - prefixed, sortable ids: `ws_`, `usr_`, `prj_`, `ses_`, plus new prefixes recorded in `AGENTS.md`;
  - every migration expand-only and tested against the previous schema with data in it.
- **Row-level security:**
  - on every workspace-scoped table;
  - each request runs in one transaction that sets `app.workspace_id` (and the user) as transaction-local settings, which the policies read;
  - the app role owns no tables, cannot bypass row-level security, and has only INSERT and SELECT on `audit_events`.
- **Cross-tenant tests:**
  - a shared test harness (`crates/db/src/testing.rs`) that every endpoint test uses for its cross-tenant negative case;
  - a test that fails if a route has no cross-tenant test.
- **Audit:** an audit event for every state-changing request, with actor, workspace, action, subject and time; ids only, no personal data.

Acceptance
- Database tests prove all of these:
  - the app role cannot `SET row_security = off`, own a table, or `UPDATE`/`DELETE` an audit row;
  - a query without the workspace setting returns no rows;
  - workspace A's rows are invisible to workspace B.
- Coverage ≥ 90% on the tenancy code.

### M1.2 Sign-in to a workspace (invite-only)

> **Amended 2026-12-21** ([0036](../decisions/0036-workspace-access-api.md)): delivered in two pull requests: first the API, schema and tests; then the admin-only tester invitations, admin MFA, the web pages and the Playwright run. Done when both have merged.

Deliverables
- **Sign-up and invitations:**
  - Cognito self-sign-up off;
  - the owner invites testers (an admin-only endpoint);
  - a signed-in user with no invitation gets no workspace rights (TM-047).
- **Workspaces and roles:**
  - create a workspace, list members, invite, change roles, remove;
  - roles owner, editor and viewer, each route declaring its permission (TM-009, TM-050);
  - the last owner cannot be removed.
- **MFA for platform admins** (Cognito, required for the admin group).
- **Per-endpoint rate limits** on the API (TM-013).
- **Swedish and English message files** for every new customer-facing string.

Acceptance
- Per-route authorisation and cross-tenant tests for every new endpoint.
- Playwright against staging: an invited tester signs in, creates a workspace and invites a second user, in Swedish; an uninvited user is refused.
- An admin without MFA is refused.

### M1.3 Three templates and the `local` SDK

> **Amended 2026-12-21** ([0038](../decisions/0038-templates-and-sdk-layout.md)): the templates and the SDK are their own workspaces; M1.3 and M1.4 come in one pull request.

Deliverables (plan section 7, decision 0005)
- **`templates/backend-rust-actix`:**
  - Actix Web, SQLx and migrations;
  - the pre-built `auth` module (sign-up with verified email, sign-in, sessions, password reset, roles);
  - `/healthz` that checks the database;
  - JSON logs with request ids;
  - tests;
  - `AGENTS.md`, `.platform/` protected-path list and `platform.yaml`;
  - `README.md` for running it without the platform.
- **`templates/frontend-react-static`:** Vite build to static files, calling only the backend API.
- **`templates/frontend-nextjs`:**
  - its own `Dockerfile`;
  - the pre-built session module;
  - calls only the backend API;
  - protected server paths listed in `.platform/`.
- **`packages/sdk-rust`:** storage, queue, email, SMS and secrets interfaces with the `local` back end (file system, in-memory queue).
- **Template CI:** every template builds, passes its tests and starts with a database in a container, on every change under `templates/` or `packages/`.

Acceptance
- CI runs each backend + frontend combination (2 combinations), and `/healthz` answers.
- The `auth` module's tests cover sign-up verification, password reset expiry and role checks.
- `CODEOWNERS` covers `templates/` (TM-053).

### M1.4 Stack recommendation at project creation

> **Amended 2026-12-21** ([0039](../decisions/0039-stack-recommendation.md)): rubric version 1 asks two questions; the cost difference is shown in US dollars until the owner sets customer prices.

Deliverables
- **`templates/stack-rubric.yaml`** (version 1):
  - at most three plain-language questions;
  - deterministic rules mapping answers to a recommendation, a one-sentence reason, the monthly cost difference and the alternative (decision 0005).
- **No model is needed:** the rubric is rules, not a prompt. The agent explains it in conversation once M1.8 exists.
- **Project creation:** answer the questions, see one recommendation, accept or choose the alternative.
- **Audit:** the choice, reasons, rubric version and template commit go to `audit_events` (TM-053).

Acceptance
- Property tests: every answer combination yields exactly one recommendation that is on the menu.
- Rubric cases mirror the evaluation suite's recommendation cases.
- Project creation writes the audit event.

### M1.5 Platform GitHub App: a repository per project

> **Amended 2026-12-21** ([0040](../decisions/0040-app-repositories-on-github.md)): the organisation is on the free plan with public repositories for now, and the App's webhook stays inactive until the platform has a fixed address. The deploy runs the real-organisation checks.

Deliverables (plan section 9, 0033)
- **Owner setup:** a runbook to create the `shipsures-apps` organisation and the platform GitHub App with the plan's permissions. The key goes into Secrets Manager.
- **Repositories:** the worker creates a private repository from the chosen templates when a project is created, with an organisation ruleset:
  - `main` has no direct pushes and applies to admins;
  - `work/*` refuses non-fast-forward pushes (TM-051).
- **Tokens:** installation tokens per repository and per job. The sandbox's token can push only `work/*` on its own repository (TM-048).
- **Webhooks:** a webhook endpoint with signature verification and replay protection, idempotent on the delivery id (TM-014).
- **Provider boundary:** GitHub calls live in their own module, with no AWS SDK outside `crates/providers/aws`.

Acceptance
- **Integration tests against the real organisation** (a test repository created and deleted per run):
  - repository created from the templates;
  - direct push to `main` refused;
  - force-push on `work/*` refused;
  - a sandbox token refused on another repository.
- Forged and replayed webhooks are refused.
- IAM simulator: only the worker role reads the App key.

### M1.6 Sandbox, egress allow-list and authenticated preview

> **Amended 2026-12-21** ([0034](../decisions/0034-sandboxes-on-fargate.md)): M1.0 found AgentCore refused on this account; sandboxes are Fargate tasks (one per session, no task role) with ECR, S3 and logs endpoints that live with the environment. Findings: [phase-1-spikes.md](phase-1-spikes.md).
>
> **Design 2026-12-21** ([0041](../decisions/0041-sandbox-egress-and-preview.md), proposed): the sandbox VPC comes from the bootstrap; DNS Firewall answers only for the allow-list; the preview proxy finds a session's task through ECS; previews of different sessions share one origin until the domain exists.

Deliverables (plan section 8; runtime chosen in M1.0)
- **`create_sandbox` and friends in `crates/providers/aws`:**
  - start a session;
  - clone the repository with the sandbox token and check out `work/<session-id>`;
  - install dependencies from a cache;
  - start the backend, frontend and a local database with seed data only (TM-042);
  - stop it when idle.
- **Sandbox network:**
  - a sandbox VPC with no route to the platform VPC;
  - outbound only through the egress proxy, which allows package registries, GitHub and later the model proxy (TM-005, TM-054).
- **Preview proxy:**
  - on its own CloudFront hostname, with no shared cookie scope with the builder;
  - access by a short-lived token bound to one session and user;
  - routes only to that session's sandbox, resolved server-side;
  - refuses internal ranges and metadata (TM-007, TM-011, TM-049).
- **Limits:** sandboxes per tester capped; idle stop (TM-052).
- **Images, signing and observability:** sandbox images built, scanned and signed like the platform images; logs, metrics, traces, alarms and a runbook for sandboxes and the proxies.

Acceptance
- **From inside a sandbox** (an automated test run on staging):
  - the platform VPC, `169.254.169.254`, RFC 1918 ranges and a host not on the list are unreachable;
  - an allow-listed registry is reachable.
- **Preview proxy tests:**
  - metadata, localhost, internal ranges and another session's sandbox are refused;
  - an expired or foreign preview token is refused;
  - a preview page cannot send the builder cookie.
- A template app starts in a sandbox and its preview loads. Both frontend kinds are tested.
- Start time and cost per sandbox hour are recorded.

### M1.7 Builder interface (Swedish first) with checkpoints and undo

> **Design 2026-12-22** ([0043](../decisions/0043-builder-chat-checkpoints-and-undo.md), proposed): checkpoints are rows for commits on `work/<session>`; undo is a new commit restoring the tree from before a checkpoint, and the sandbox fast-forwards to it; live updates by server-sent events; the preview in a frame through a partitioned cookie and builder-only `frame-ancestors`; the browser test seeds its checkpoint with a one-off worker task limited to test repositories.

Deliverables (plan section 8, "What the customer sees")
- **The builder:**
  - a chat panel and a preview panel;
  - a status strip;
  - streamed progress over server-sent events, authorised per session (TM-049);
  - Swedish first, English second, no technical terms;
  - WCAG 2.2 AA.
- **Checkpoint history in plain language.** Undo adds a new commit that restores the earlier tree and never rewrites history (TM-051).
- **Key-like text in chat is blocked before it is stored or reaches the model.**
  - The detector covers known key formats and high-entropy tokens, with property tests (TM-006).
  - The customer gets a plain message telling them to use the secure field (that field arrives in Phase 2) and to rotate the key.
- **Message limits:** per-user message and stream limits; a message size limit (TM-052).

Acceptance
- Playwright against staging, in Swedish:
  - sign in, create a project, open the builder;
  - the template app appears in the preview;
  - a seeded checkpoint can be undone, and the preview shows the earlier state.
- A seeded key in chat is blocked, and nothing reaches storage or logs.
- Accessibility check (axe) on the builder pages passes.

### M1.8 Model proxy and the agent in the sandbox

Deliverables
- **Two decision notes first:**
  - the agent framework: model-neutral, maintained, supports Bedrock, tool use and streaming, open licence;
  - the model proxy: where it runs and how sandboxes reach it through the egress proxy.
- **The model proxy:**
  - calls Bedrock through `crates/providers/aws` with its own IAM role, limited to the allowed models in `eu-north-1`. There is no model key;
  - sandboxes get a per-session proxy credential (TM-015);
  - redaction before every model call and before logging (TM-006).
- **Token metering:**
  - per session into `usage_events`;
  - a budget per request and per period;
  - a hard monthly cap in USD across the platform, starting at USD 5 (TM-025, 0033).
- **`apps/agent-runner`:**
  - TypeScript with the chosen framework; runs only inside sandboxes;
  - tools scoped to the workspace;
  - starts every session with `AGENTS.md`, the manifest catalog and the module docs;
  - commits a checkpoint after each successful step, with tests run first;
  - loop detection, then a question to the customer;
  - two summaries per change.
- **Injection cases:** repository content asking the agent to push `main`, exfiltrate data or edit protected paths (TM-002).

Acceptance
- From sign-up, a tester adds a feature to the template app through chat and sees it in the preview, with no step outside the product.
- An exhausted budget stops work.
- The sandbox environment holds no AWS credentials.
- The IAM simulator shows the proxy role cannot invoke a model off the list or in another region.
- An injection case cannot push `main` or reach a host not on the list.

### M1.9 Spike S1 and the evaluation suite: choosing the model

Deliverables
- **Spike S1, now a model comparison** (0033):
  - at least three candidates, starting with Qwen3 Coder 480B, Mistral Devstral 2, and one of GLM-5, DeepSeek V3.2 or Kimi K2.5;
  - measures: success rate, tokens and cost, time and failure modes, in Swedish and English, on the Actix backend with each frontend.
- **The evaluation suite:**
  - a fixed set of build tasks in Swedish and English on every template, including stack-recommendation cases and injection cases;
  - it reports success rate, cost and time;
  - it runs whenever a prompt, model or template changes, within the model cap.
- **A decision note** records the chosen model and its numbers.

Acceptance
- The suite runs on every template and includes recommendation cases.
- Its results are stored per run.
- The chosen model is set in the proxy by configuration only.

### M1.10 Phase report

`docs/phases/phase-1-report.md` from the template. Then stop and wait for "Phase 1 approved". If no candidate model lets a tester complete the gate's task, the report says so with the numbers, and the gate is not claimed.

## Threats this phase adds or changes

Full rows in `docs/threat-model/controls-map.md`.

| Threat | Milestone |
| --- | --- |
| TM-005 sandbox escape or internal reach (updated for 0033) | M1.6 |
| TM-006 secrets in prompts or logs | M1.7, M1.8 |
| TM-007 preview SSRF | M1.6 |
| TM-008 cross-tenant data | M1.1 and every endpoint |
| TM-009 route without authorisation | every endpoint |
| TM-011 preview attacks the builder (updated for 0033) | M1.6 |
| TM-014 forged webhooks (GitHub) | M1.5 |
| TM-015 model proxy abuse (no key; proxy role limited to listed models) | M1.8 |
| TM-018 audit tampering (audit_events) | M1.1 |
| TM-025 runaway agent cost | M1.8 |
| TM-040 admin abuse (admin actions audited, MFA) | M1.2 |
| TM-041 unsafe generated code (templates' protected paths) | M1.3 |
| TM-042 production data in previews | M1.6 |
| **TM-047** uninvited sign-up | M1.2 |
| **TM-048** platform GitHub App key and token scope | M1.5 |
| **TM-049** another workspace's session, stream or preview | M1.6, M1.7 |
| **TM-050** role escalation inside a workspace | M1.2 |
| **TM-051** checkpoint history rewritten | M1.5, M1.7 |
| **TM-052** flooding chat, streams or sandboxes | M1.6, M1.7 |
| **TM-053** tampered template or rubric | M1.3, M1.4 |
| **TM-054** egress proxy abuse | M1.6 |

## Gate statements and how each is proven

| Gate statement (roadmap) | Proof |
| --- | --- |
| From sign-up, a tester adds a feature to the template app through chat and sees it working in the preview, with no step outside the product | Playwright against staging, plus a recorded demo script (M1.8) |
| Both frontend templates build and run in the preview | Template CI (M1.3) and the sandbox test for both frontend kinds (M1.6) |
| The stack recommendation works at project creation | Property tests and Playwright (M1.4) |
| The evaluation suite runs on every template and includes recommendation cases | Suite results stored per run (M1.9) |

Also required by the definition of done (`AGENTS.md` §9):
- a cross-tenant negative test for every endpoint;
- logs, metrics, traces, alarms and a runbook for every new component;
- rollback exercised for this phase's deploys and migrations;
- coverage at least 80% overall and 90% on tenancy, authorisation and pipeline code.

## Risks

- **Open models may be weaker than Claude,** above all in Swedish. The evaluation suite measures it. If no candidate is good enough, the owner chooses between a paid Claude option (the Anthropic API, or Bedrock on a paid plan) and a narrower first product.
- **Model spend uses the AWS credits.** The proxy's hard cap and the budget alerts keep it inside USD 15 a month in total.
- **AgentCore on the Free plan** may be unavailable or uncovered (0033). Fallback: Fargate tasks in the sandbox VPC, decided in M1.0.
- **One account** (0029): sandboxes share the account with the platform. They are separated by VPC, IAM and the egress allow-list, testers only.
- **Shared preview origin** until the domain is bought (Q13).
- **Credits:** sandboxes add usage. The budget alerts at 50/80/100% and the brake (decision 0029) stay in force; the reaper stops idle sandboxes.
