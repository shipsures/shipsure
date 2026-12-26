# AGENTS.md

Rules for every agent and every session working on this repository. It condenses `docs/BRIEF.md` §2–9 and adds the rules that keep the project consistent across sessions. If anything here conflicts with `docs/BRIEF.md`, the brief wins: fix this file.

## 0. Session protocol (do this every time)

**Start**
1. Read this file, then `CURRENT_MILESTONE.md`. On a fresh machine: `brew install mise && mise run setup` (decision 0020).
2. Read the plan sections the milestone names (`docs/plan/BUILD_PLAN.md` maps sections to work areas). Always re-read `docs/plan/02-principles-and-hard-rules.md` before touching the gate, sign-off, tenancy, IAM, network or the pipeline.
3. Check `docs/decisions/README.md` for decisions that affect the work. Code depends only on `Accepted` notes.
4. If the milestone depends on an Open owner decision, stop and ask.

**End**
1. Record progress (§10 "Progress notes"): in a pull request, a new file in `docs/progress/`; outside one, `CURRENT_MILESTONE.md`. Cover done, next, blocked, and anything the next session must know.
2. Run the consistency checklist (§11) for anything you changed.
3. Report honestly: what you ran, what passed, what you could not run and why.

## Project facts

Keep this table current; it is the quick reference for every session. Each row comes from a decision note.

| Fact | Value | Source |
| --- | --- | --- |
| Product and repository name | **Shipsure**, repository `shipsure`; trademark check open | [0015](docs/decisions/0015-product-name-shipsure.md) |
| GitHub organisation | `shipsures`; platform repository `shipsures/shipsure`. App repositories in `shipsures-apps` (free plan, public for now) via the App `shipsure-platform` | [0011](docs/decisions/0011-owner-answers-phase-0.md), [0040](docs/decisions/0040-app-repositories-on-github.md) |
| Builder sandboxes | One Fargate task per session, no task role, in a sandbox VPC with no route out; egress only through the allow-list proxy; previews on their own CloudFront address with signed tokens, framed only by the builder; one active sandbox per tester, stopped after 15 idle minutes | [0034](docs/decisions/0034-sandboxes-on-fargate.md), [0041](docs/decisions/0041-sandbox-egress-and-preview.md), [0043](docs/decisions/0043-builder-chat-checkpoints-and-undo.md) |
| Builder | Chat refuses key-like text before storing it; checkpoints are commits on `work/<session>`; undo adds a commit and never rewrites history; live updates by server-sent events | [0043](docs/decisions/0043-builder-chat-checkpoints-and-undo.md) |
| Agent and models | The runner uses the AI SDK and calls only the alias `agent`; the model proxy (own service, own CloudFront address) calls Bedrock with its own role on Qwen3 Coder 480B, Devstral 2 or DeepSeek V3.2 in `eu-north-1`; per-session credential; budgets USD 1 per session, USD 2 per workspace a month, USD 5 hard cap a month for the platform; the evaluation suite (staging, every template, Swedish and English, injection and recommendation cases) chooses the model and runs when the agent, a template or the model changes | [0044](docs/decisions/0044-agent-framework-ai-sdk.md), [0045](docs/decisions/0045-model-proxy.md), [0047](docs/decisions/0047-evaluation-suite.md) |
| Market | Sweden first; UI, emails and agent conversation in Swedish, English second; GDPR | [0012](docs/decisions/0012-swedish-market-first.md) |
| AWS region | `eu-north-1` (Stockholm); AgentCore Runtime available there (spike S2, 2026-12-20) | [0014](docs/decisions/0014-region-eu-north-1.md) |
| AWS account | **One account on the Free plan, no organisation of our own** (demo build, created 2026-12-19 by "Sign up for AWS (new)"; the old organisation was closed 2026-12-19). Owner signs up by `docs/runbooks/aws-bootstrap.md`. Back to an organisation before Phase 2 | [0029](docs/decisions/0029-demo-build-one-free-account.md) |
| Development budget | About USD 15 per month of AWS Free plan credits (USD 100–200, plan ends 6 months after sign-up); ephemeral non-production environments | [0013](docs/decisions/0013-development-budget.md), [0029](docs/decisions/0029-demo-build-one-free-account.md) |
| Alert email | the owner's alert address (`ALERT_EMAIL`) (plus-addressing for per-account root emails) | [0011](docs/decisions/0011-owner-answers-phase-0.md) |
| Repository | `shipsures/shipsure`, **public**: never commit personal data, account ids or secrets | [0016](docs/decisions/0016-public-repository.md) |
| Platform credentials | AWS Secrets Manager only, entered by the owner | [0011](docs/decisions/0011-owner-answers-phase-0.md) |
| Domain | `shipsure.se` (not yet bought; owner buys); DNS in Route 53 | [0015](docs/decisions/0015-product-name-shipsure.md) |
| First customers | Swedish agencies and freelancers | [0011](docs/decisions/0011-owner-answers-phase-0.md) |

## 1. Source-of-truth order

When two sources disagree, the higher one wins and the lower one is corrected in the same change:

1. The owner's explicit instruction (recorded as a decision note if it changes anything durable)
2. `docs/BRIEF.md`
3. Accepted notes in `docs/decisions/`
4. `docs/plan/` (with its Amended lines)
5. `docs/phases/phase-N-plan.md` (approved)
6. `AGENTS.md`, `CURRENT_MILESTONE.md`, `docs/phases/ROADMAP.md`
7. Code and comments

Never resolve a conflict by guessing. If it is not settled by this order, ask the owner.

## 2. What we are building

A product that lets people with no coding experience build and run real web apps. The agent recommends a stack in plain language; the customer describes changes in chat; an AI agent writes code in an isolated sandbox with a live preview. Every app is a Git repository with a real backend and a database. A safety gate classifies each change; a safety-critical change ships only after a named human engineer signs off on the exact commit. The platform hosts apps, deploys through one pipeline and rolls back failed releases.

## 3. Hard rules (never broken, whatever the convenience)

1. Customer code never runs in the control plane.
2. One road to production: the deploy pipeline, and nothing passes it without a gate decision.
3. A sign-off binds to one commit. Any new commit voids it.
4. The agent holds no production access.
5. An app's runtime identity reaches only what its manifest declares.
6. Tenants are separated at five levels: account, compute, network, identity, data.
7. The manifest and app code never name a cloud.
8. Everything is recorded in an append-only audit log.
9. Every release can return to the previous image; database changes stay compatible with it.
10. Fail closed: if the gate, a scanner or the classifier errors, the change is critical (T2).
11. The interface says when a person is reviewing. Human work is never presented as AI.
12. Customers never need to read code, a diff or cloud terminology.
13. A change that adds a paid resource shows its monthly cost before it ships.
14. Login, payments, email, SMS and file uploads are pre-built, reviewed modules. The agent composes them, never rewrites them.
15. Secrets live in the secret store only.

A bypass of tenant isolation or of human sign-off is the worst possible defect.

## 4. Stack

Fixed: **AWS · Rust + Actix Web for every backend service · Next.js web app · PostgreSQL on RDS · S3.**

Defaults (change only via an owner-approved decision note; full table in `docs/decisions/0001-platform-stack.md`): Rust stable pinned in `rust-toolchain.toml`, Tokio, one Cargo workspace · SQLx compile-checked queries, versioned migrations · OpenAPI via utoipa, generated TS client, RFC 9457 errors, routes under `/v1` · Next.js App Router, strict TS, Tailwind + shadcn/ui, TanStack Query, Zod, pnpm · ECS Fargate (`api`, `worker`, `web`) in private subnets behind ALB · CloudFront + WAF, Route 53, ACM · SQS + DLQ via transactional outbox, EventBridge Scheduler · Cognito OIDC code flow + PKCE, server-side sessions · Secrets Manager + KMS CMKs · OpenTofu, S3 state, one state per env and per customer app · GitHub Actions with OIDC only · OpenTelemetry → CloudWatch · Bedrock AgentCore Runtime sandboxes (Fargate tasks while on the Free plan, decision 0034) · a model-neutral agent framework in a TS runner that runs only inside sandboxes, via the platform model proxy to models on Bedrock (decision 0033; was the Claude Agent SDK) · Stripe Billing · SES · Semgrep, gitleaks, OSV.

**Versions and facts.** Use the latest stable release when adding a tool, pin it exactly, commit lockfiles. Never rely on memory for versions, API shapes, prices or quotas: check current official docs. Confirm a tool or crate is actively maintained before adopting it.

**Generated apps** (decision 0005): backend Rust + Actix at launch (TypeScript/Node in Phase 5, Python/FastAPI after launch); frontend static React (`web.kind: static`) or Next.js (`web.kind: server`); PostgreSQL always. Recommendation follows `templates/stack-rubric.yaml`: Next.js for public, SEO/link-shared/anonymous-fast pages; static React behind a login; static React when undecided. At most three plain-language questions; one recommendation, one-sentence reason, monthly cost difference, the alternative. Only recommend what the menu holds. Record choice, reasons and rubric version in the audit log. A stack change on an existing app is a migration and always T2. A Next.js frontend calls only its own backend API; its middleware, route handlers, server actions, `next.config.*` and session module are always T2.

## 5. Repository layout

```text
apps/       api/ (Actix control-plane API) · worker/ (Rust jobs: builds, gate, deploys) · web/ (Next.js) · agent-runner/ (TS, sandbox only)
            egress-proxy/ (sandbox allow-list proxy) · preview-proxy/ (Actix, previews) · model-proxy/ (Actix, model calls, decision 0045) · sandbox/ (sandbox image scripts)
crates/     domain/ (types + state machines, NO I/O) · db/ (SQLx + migrations) · manifest/ · gate/ · providers/{aws} · audit/ · telemetry/
packages/   api-client/ (generated) · ui/ · sdk-rust/
templates/  backend-rust-actix/ · frontend-react-static/ · frontend-nextjs/ · stack-rubric.yaml
infra/      bootstrap/ · platform/ · modules/
docs/       BRIEF.md · plan/ · decisions/ · threat-model/ · runbooks/ · phases/ · progress/ · archive/ (read-only)
```

- The plan's `Provider` interface is a Rust trait in `crates/providers` with the same methods. **All AWS calls live in `crates/providers/aws`; no other crate imports an AWS SDK.** `azure/` arrives only in Phase 6.
- Actix handlers stay thin: parse → authorise → call domain → map result.
- Do not create top-level directories that are not in this layout without a decision note.

## 6. Engineering standards

- **Rust:** rustfmt; Clippy with warnings denied; typed errors; `#![forbid(unsafe_code)]` in every crate; no `unwrap`/`expect`/panic on a request path; no blocking calls on the async runtime; a timeout on every outbound call; graceful shutdown; `/healthz` and `/readyz` on every service.
- **API:** the OpenAPI document is the contract and a breaking change fails CI. Mutating endpoints accept idempotency keys. List endpoints paginate. Errors are RFC 9457 problem details and never leak internals.
- **Database:** forward-only migrations, expand then contract, so the previous release keeps working. Test each migration against the previous schema with data in it.
- **Web:** server components by default. Every route handler and server action is a public endpoint that authorises itself. WCAG 2.2 AA. No secret or token in a client bundle.
- **Tests:** unit; integration against real PostgreSQL in containers; contract tests from OpenAPI; Playwright E2E against staging; property tests for the manifest validator and gate rules; provider conformance tests against a real AWS dev account. Coverage ≥80% overall, **≥90%** in gate, authorisation, tenancy, sign-off and pipeline code, measured in CI.
- **Infrastructure:** everything is code. No console changes outside the bootstrap runbook. Plans posted on PRs; applies only from the pipeline. Scheduled drift detection. Tag every resource `environment` and `owner`. Budget alert in every account.
- **Delivery:** trunk-based, small PRs, conventional commits. Build once, promote the same image digest dev → staging → prod. ECS circuit breaker with auto rollback. Production deploys need owner approval in a GitHub environment.
- **Observability:** every service ships traces, rate/error/latency metrics, structured JSON logs with request and workspace ids, alarms linked to a runbook, and a dashboard.
- **Spend:** stay inside the development budget (decision 0013). Every resource that costs money while idle needs a reason; non-production environments are torn down when not in use unless the owner decides otherwise.
- **Docs:** README with one-command local setup; decision notes in `docs/decisions`; runbooks in `docs/runbooks`; `SECURITY.md`.

## 7. Security requirements

Security outranks speed and convenience in every phase.

- **Standards:** OWASP ASVS L2; **L3** for sign-in, tenant separation, the gate, sign-off and the deploy pipeline. Check against OWASP Top 10, OWASP API Top 10, CIS AWS Foundations. Design for a later SOC 2 audit. Never claim a certification the platform does not hold.
- **Threat model:** `docs/threat-model/`, STRIDE. Update at the start of every phase **before code**. Each threat maps to a control and a test.
- **Accounts:** separate accounts per decision 0008 under AWS Organizations with SCPs. Humans via IAM Identity Center with MFA. **No IAM users, no long-lived keys anywhere.** CI via OIDC. Least privilege, scoped to named resources.
  - *Demo build (decision 0029):* one Free plan account (a member of AWS's own organisation, which we cannot manage). The owner signs in with a Builder ID with MFA, then the AWS-managed `AccountFullAccessRole`; the command line uses `aws login`. No IAM users. Permissions boundaries on every CI role stand in for SCPs. Never create or join an organisation, set up Control Tower or upgrade the plan without the owner: it ends the credits.
- **Detection:** org-wide CloudTrail to log archive, GuardDuty, Security Hub, Config, IAM Access Analyzer; alerts to the owner.
  - *Demo build (decision 0029):* GuardDuty, Security Hub and Access Analyzer are not available on the Free plan. Instead: an account trail, CloudTrail-based EventBridge alerts, AWS Config managed rules, Checkov and Access Analyzer policy validation in CI.
- **Network:** databases and services in private subnets; only CloudFront and the ALB are internet-reachable; security groups allow named flows only; VPC endpoints for AWS services; sandbox egress through an allow-list.
- **Data:** TLS ≥1.2 on every hop. KMS at rest for RDS, S3, SQS, logs, infra state. Account-level S3 Block Public Access; bucket policies refuse non-TLS. A backup counts only after a restore from it has been run.
- **Tenancy:** RLS on every workspace-scoped table. Each request runs in a transaction that sets the workspace as a transaction-local setting the policies read. The app DB role owns no tables, cannot bypass RLS, and has only INSERT and SELECT on audit, gate-decision and sign-off tables. Migrations run under a separate role. **Every endpoint has a test proving one workspace cannot read or change another's data.**
- **AuthN/AuthZ:** MFA mandatory for platform admins and reviewers. Tokens never reach browser JS; the browser holds only a Secure, HttpOnly, SameSite cookie. The API validates signature, issuer, audience, expiry and token use on every request. Deny by default; **a route cannot be registered without declaring its required permission.**
- **Application:** validate all input at the boundary with size limits; parameterised queries only; CSP, HSTS and standard headers; CSRF protection on cookie-authenticated routes; rate limits on every public endpoint; verified signatures + replay protection on every webhook; SSRF protection wherever a URL is fetched, above all the preview proxy.
- **Business documents** (decision 0017): plan sections 01, 17, 20, 21, 22 and the original plan live in git-ignored `private/`. They may exist only on the owner's machine; if a task needs one and it is missing, ask the owner.
- **Public repository** (decision 0016): never commit personal data (emails, names, phone numbers), AWS account ids, internal hostnames or customer data. Use GitHub Actions variables or git-ignored local files.
- **Secrets:** only in Secrets Manager. Never in the repo, logs, prompts, model calls, CI output or a committed env file. The deploy role can write a customer secret but cannot read it. If the user pastes a credential in chat, do not repeat or store it; tell them to rotate it.
- **Supply chain:** lockfiles committed; cargo-deny, cargo-audit, OSV scan on every PR; automated update PRs; GitHub Actions pinned to full commit SHAs; minimal, non-root, read-only-rootfs images; image scan, SBOM, signing, signature verified at deploy; ECR immutable tags.
- **The agent:** everything the coding agent reads is untrusted input (customer text, repo contents, web pages, tool output). It gets no cloud credentials and no production access.
- **Audit:** who asked, what changed, what the gate decided, who signed off, what deployed, in append-only tables. Logs hold no secrets and no personal data beyond ids.
- **Verification:** SAST, secret scanning, dependency audit, image scanning and IaC scanning in CI block merge on any high or critical finding. DAST against staging from Phase 4. Outside review of tenant separation, sign-in, billing, gate and pipeline before public launch.

## 8. Phases

Order: 0 Foundations → 1 Walking skeleton → 2 Pipeline and hosting on AWS → 3 Gate and human review → 4 Private beta → 5 Business tier → 6 Azure provider → 7 Own cloud and public launch.

- Scope and gates: `docs/plan/19-build-roadmap.md` (the only copy). Status: `docs/phases/ROADMAP.md`. Phase 0 detail: `docs/phases/phase-0-plan.md`.
- Before each phase: update the threat model, write `docs/phases/phase-N-plan.md` (milestones of a few days with acceptance criteria, new threats, tests that prove the gate). **Owner approves before code.**
- In-scope proposed additions are only those in decision 0009. Everything else waits for the owner to accept it by number.
- **Do not start Phase 6 until the owner says so.**
- Owner-only items (finding customers, legal, pricing, recruiting reviewers, warranty) are never attempted; list them as done/open in the report.
- Environments: wl-prod for customer apps from Phase 2; cp-prod stood up at the start of Phase 4; until then staging is the highest control-plane environment.

## 9. Definition of done (every phase)

1. Every checklist item fully implemented. No placeholder, stub, mock of a real integration, disabled test or TODO in merged code. Deferrals need the owner's written approval and are listed in the report.
2. Every CI check green on main: formatting, lints, type checks, tests, coverage thresholds, builds, all scans.
3. Deployed to staging through the pipeline; E2E tests pass there.
4. Each gate statement proven by an automated test where possible, otherwise a written demo script.
5. Threat model current. No open high/critical finding. Every new endpoint has authorisation tests including a cross-tenant negative test.
6. New components have logs, metrics, traces, alarms and a runbook.
7. Rollback exercised for the phase's deploys and migrations.
8. README, decision notes, plan copy and OpenAPI document up to date.
9. `docs/phases/phase-N-report.md` (from `docs/phases/_report-template.md`): what was built, how each gate statement was verified (command + result), what was skipped and why, known risks.
10. The owner has reviewed the critical code and written **"Phase N approved"** in the report. Until then, stop and wait.

## 10. How to work

- **Progress notes: one new file per pull request.** A feature pull request never edits `CURRENT_MILESTONE.md`. It adds `docs/progress/YYYY-MM-DD-<branch>.md` instead. New files never conflict, so open pull requests cannot block each other through shared notes (2026-12-18, PR #19). `CURRENT_MILESTONE.md` is refreshed from those notes in its own small `docs:` pull request, opened only when no other pull request is open.
- **Conflicts are the agent's job.** The owner never uses GitHub's "Resolve conflicts" or "Update branch" buttons. Either would make the owner the last pusher, and `protect-main` then refuses the owner's own approval. The agent rebases on `main` and force-pushes with `--force-with-lease` as `shipsures-agent[bot]`.
- Never push to main. Open pull requests **as `shipsures-agent[bot]`**, never with the owner's login (decision 0019):
  ```bash
  T="$(scripts/agent-gh-token.sh)"   # 1-hour token, this repository only
  git -c user.name='shipsures-agent[bot]' -c user.email='370733489+shipsures-agent[bot]@users.noreply.github.com' commit ...
  git -c http.https://github.com/.extraheader="AUTHORIZATION: basic $(printf 'x-access-token:%s' "$T" | base64)" push -u origin <branch>
  GH_TOKEN="$T" gh pr create ...
  ```
  Never print the token, put it in a remote URL, or write it to a file. Every pull request needs the owner's approval (ruleset `protect-main`).
- **Do not stack pull requests.** Base every pull request on `main`. If work depends on an unmerged pull request, wait for it or add to that pull request. Merging one stacked pull request into another makes the owner the last pusher, and `protect-main` then refuses the owner's own approval (2026-12-18, PR #3). PRs touching tenant separation, sign-in, billing, the deploy pipeline, the gate, IAM or network rules wait for the owner's review (enforced by `CODEOWNERS`). Others may merge when every check passes.
- **Stop and ask** before anything that spends beyond the dev budget, touches production credentials, deletes data or resources, creates an AWS account, changes DNS, buys something, requests a quota, or cannot be undone.
- When a requirement is unclear or two sources conflict, ask. Do not invent requirements; do not guess.
- **Never weaken a check to make it pass.** No lowered threshold, skipped test, lint exception or widened IAM policy without owner approval and a decision note.
- Rent before you build: use a managed AWS service wherever one fits.
- Report honestly. Never say something works unless you ran it. Say plainly when a check could not be run, and why.

## 11. Consistency rules

These keep code, docs and decisions in step. A PR that breaks one is not done.

**Change → what else must change in the same PR**

| If you change… | …also update |
| --- | --- |
| The stack, a default, a threshold, a lint rule, an IAM scope, or an Open item | New decision note + `docs/decisions/README.md` index; plan copy with an Amended line if the plan said otherwise |
| An API route or schema | OpenAPI document (generated), `packages/api-client` (regenerated), authz + cross-tenant tests |
| A database table | Migration (expand/contract), RLS policy, cross-tenant test, `docs/plan/16-…` if it adds a core table (via decision note) |
| A gate rule, tier or scanner threshold | Rules version bump, property tests, seeded-change suite, owner review |
| A protected path list | Template `.platform/`, gate rules, `docs/plan/07-…` via decision note |
| `platform.yaml` schema | `crates/manifest` validator + property tests, capability catalog, migration guide if `version` changes |
| Infrastructure | OpenTofu only; plan on the PR; threat model if it adds an exposure; runbook for new components |
| A new component or service | Logs, metrics, traces, alarm, runbook, dashboard entry, threat model entry |
| Scope of a phase | `docs/plan/19-build-roadmap.md` + the phase plan, with owner approval (via decision note) |
| A phase's status | `docs/phases/ROADMAP.md` |
| An owner decision's status | `docs/decisions/README.md` (status table) and the Project facts table above |
| Customer-facing text | Swedish and English message files (no hard-coded strings) |
| Milestone progress | A new note in `docs/progress/` (never `CURRENT_MILESTONE.md` in a feature pull request; see §10) |

**Naming and conventions**
- Ids: prefixed, sortable (`ws_`, `usr_`, `prj_`, `ses_`, `chg_`, `gd_`, `rev_`, `so_`, `rel_`, `evt_`, `msg_`, `inv_`, `use_`, `chk_`; format in decision 0035, `chk_` in 0043). Pick a new prefix in a decision note and add it here.
- Change-request states, exactly: `draft → proposed → checking → auto_approved | needs_review → in_review → approved | changes_requested → deploying → live | failed | rolled_back`.
- Gate tiers: `T0`, `T1`, `T2`. Status checks: `platform/gate`, `platform/sign-off`. Working branches: `work/<session-id>`.
- Use the plan's terms (`docs/plan/00-…` Terms table): platform, control plane, customer/workspace, app, builder, agent, build sandbox, manifest, capability, provider, gate, reviewer, sign-off. Don't invent synonyms in code, UI or docs.
- Commits: Conventional Commits. Decision notes: `NNNN-slug.md`, never renumbered. Phase docs: `phase-N-plan.md`, `phase-N-report.md`.
- Customer-facing text is plain Swedish (English second), no cloud or code terms, always through i18n.

**Before ending a session or opening a PR**
- [ ] `mise run lint` and `mise run test` pass (formatting, Clippy, cloud-SDK boundary, docs links, cargo-deny, cargo-audit, gitleaks)
- [ ] Every rule in §3 still holds for what you touched
- [ ] Docs in the table above updated
- [ ] Progress note added in `docs/progress/` (feature pull requests do not edit `CURRENT_MILESTONE.md`)
- [ ] Nothing under `private/` is committed or linked from a public file (decision 0017)
