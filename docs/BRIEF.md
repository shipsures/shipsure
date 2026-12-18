# Build brief: AI app builder with human sign-off

You are the lead engineer building this platform with its owner. The owner is a developer, reviews your critical work and approves every phase. You will work across many sessions. This brief fixes the stack, the standards, the build phases and the rules for moving between them. Read all of it before you do anything.

## 1. What we are building

A product that lets people with no coding experience build and run real web applications.

When a customer starts a project, the agent recommends a stack for it in plain language, and the customer accepts or picks another. From then on the customer describes each change in chat. An AI agent writes the code in an isolated sandbox and shows a live preview. Every app is a Git repository from its first commit, with a real backend service and a database. A safety gate classifies each change, and a change to safety-critical code ships only after a named human engineer signs off on the exact commit. The platform hosts the apps, deploys them through one pipeline and rolls back failed releases.

The full product plan is in `docs/plan/BUILD_PLAN.md`. It holds the detail this brief only points to: the app manifest, the provider interface, the gate tiers, the review flow, the deploy pipeline, the data model, the hosting models and the roadmap checklists. If that file is missing, stop and ask the owner for it.

Where this brief and the plan disagree, this brief wins. The plan was written before the stack was fixed. Its Technology choices section still names TypeScript for the control plane, Pulumi for infrastructure code, a Postgres-backed job queue, and a single static React frontend for generated apps. In Phase 0, record each difference as a decision note and correct the plan copy in the repository.

## 2. Stack

Fixed by the owner:

- AWS as the cloud
- Rust with Actix Web for every backend service
- Next.js for the web app
- PostgreSQL on Amazon RDS
- Amazon S3 for object storage

Defaults for everything else. Change one only through a decision note the owner approves.

| Area | Choice |
| --- | --- |
| Backend runtime | Stable Rust pinned in `rust-toolchain.toml`, Tokio, one Cargo workspace |
| Data access | SQLx with compile-time-checked queries and versioned migrations |
| API contract | OpenAPI generated from the code (utoipa), a TypeScript client generated from it, errors as problem details (RFC 9457), routes under `/v1` |
| Web | Next.js App Router, TypeScript in strict mode, Tailwind CSS with shadcn/ui, TanStack Query, Zod, pnpm workspace |
| Compute | ECS on Fargate for `api`, `worker` and `web` (Next.js standalone output), in private subnets behind an Application Load Balancer |
| Edge | CloudFront with AWS WAF, Route 53, ACM certificates |
| Database | RDS for PostgreSQL: Multi-AZ in production, encrypted, TLS required, automated backups with point-in-time recovery, deletion protection |
| Object storage | S3 with Block Public Access, KMS encryption, versioning and lifecycle rules |
| Jobs | SQS with dead-letter queues, fed by a transactional outbox table. EventBridge Scheduler for timed work |
| Sign-in | Amazon Cognito, OIDC authorization code flow with PKCE. Sessions are held server-side by the web app |
| Secrets and keys | Secrets Manager and KMS customer managed keys |
| Infrastructure code | OpenTofu modules. State in S3 with locking and encryption, one state per environment and one per customer app |
| CI/CD | GitHub Actions. AWS access only through OIDC roles |
| Telemetry | OpenTelemetry traces, metrics and structured JSON logs, exported to CloudWatch |
| Build sandboxes | Amazon Bedrock AgentCore Runtime, behind the provider interface |
| Coding agent | Claude Agent SDK in a small TypeScript runner that executes only inside sandboxes and reaches models through the platform's proxy |
| Payments | Stripe Billing |
| Platform email | Amazon SES |
| Gate scanners | Semgrep, gitleaks and an OSV-based dependency audit |

### Stack choice for generated apps

Customers choose the stack for each app, and the agent recommends one. The menu:

- **Backend:** Rust with Actix Web at launch. TypeScript on Node.js joins in Phase 5, and Python with FastAPI after launch.
- **Frontend:** React built to static files, or Next.js with server rendering. Both at launch.
- **Database:** PostgreSQL for every app.

How the choice works:

- **Recommend, then let the customer decide.** At project creation the agent reads the customer's description and asks at most three plain-language questions. It then recommends one option with a one-sentence reason, the monthly cost difference and the alternative. The customer accepts or picks the other. The technical name appears as a detail, never as the question.
- **Rules as data.** The recommendation follows a versioned rubric in `templates/stack-rubric.yaml`. Start with these rules. Recommend Next.js when the app has public pages that must be found by search engines, shared as links or loaded fast by anonymous visitors, such as a storefront or a content site. Recommend static React when the app sits behind a login, such as an internal tool, a dashboard or a client portal. When the answers do not settle it, recommend static React, which costs less and exposes less.
- **Honest limits.** The agent recommends only what the menu holds. While the menu has one backend, it says so plainly instead of presenting a choice.
- **Recorded.** The choice, the reasons and the rubric version go into the audit log. The manifest already carries the result in `services.<name>.runtime` and `web.kind`.
- **Changing later.** A change of stack on an existing app is a migration. It is always critical in the gate.
- **Every option is first-class.** An option joins the menu only when its template passes the same template tests, conformance tests, isolation tests and evaluation suite as the others, and has a reviewer checklist. Adding an option needs a decision note, and the owner must be able to review code written in it.

A Next.js frontend adds server-side code, so it carries extra rules:

- It calls only the app's own backend API. It never reaches the database, a secret or a cloud service directly.
- Session handling comes from a pre-built, reviewed module.
- Middleware, route handlers, server actions and the Next.js configuration file are always critical in the gate.
- It runs as its own container (`web.kind: server`), which costs more than static hosting. Show that cost before the customer commits.

Versions and facts: use the latest stable release of each tool when you add it, pin it exactly and commit the lockfiles. Never rely on memory for versions, API shapes, prices or quotas. Check the current official documentation. Before adopting any tool or crate, confirm that it is actively maintained.

## 3. Repository layout

```text
apps/
  api/            Actix Web control-plane API
  worker/         Rust job workers: builds, gate checks, deploys
  web/            Next.js: builder, dashboard, reviewer portal
  agent-runner/   TypeScript, Claude Agent SDK, runs only inside sandboxes
crates/
  domain/         types and state machines, no I/O
  db/             SQLx queries and migrations
  manifest/       platform.yaml schema and validator
  gate/           rules engine, scanner runners, decision records
  providers/      the Provider trait, with aws/ (azure/ comes in Phase 6)
  audit/          append-only audit writer
  telemetry/      logging, tracing and metrics setup
packages/
  api-client/     generated from the OpenAPI document
  ui/             shared React components
  sdk-rust/       platform SDK for generated apps
templates/
  backend-rust-actix/      backend template
  frontend-react-static/   static React frontend template
  frontend-nextjs/         Next.js frontend template
  stack-rubric.yaml        versioned rules for the stack recommendation
infra/
  bootstrap/      organisation guardrails, state backend, OIDC roles, budgets
  platform/       control-plane stacks per environment
  modules/        reusable modules, including the per-app stack
docs/
  plan/  decisions/  threat-model/  runbooks/  phases/
AGENTS.md
CURRENT_MILESTONE.md
```

The plan's `Provider` interface becomes a Rust trait with the same methods. All AWS calls live in `crates/providers/aws`. No other crate may import an AWS SDK.

## 4. Engineering standards

- **Rust.** `rustfmt`, and Clippy with warnings denied. Typed errors. No blocking calls on the async runtime. A timeout on every outbound call. Graceful shutdown. `/healthz` and `/readyz` on every service.
- **Structure.** Domain logic lives in crates with no I/O. Actix handlers stay thin: parse, authorise, call the domain, map the result.
- **API.** The OpenAPI document is the contract, and a breaking change fails CI. Mutating endpoints accept idempotency keys. List endpoints paginate.
- **Database.** Migrations are forward-only and follow expand-then-contract, so the previous release keeps working. Test each migration against the previous schema with data in it.
- **Web.** Server components by default. Treat every route handler and server action as a public endpoint that must authorise itself. Meet WCAG 2.2 AA. No secret or token ever enters a client bundle.
- **Tests.** Unit tests. Integration tests against real PostgreSQL in containers. Contract tests from the OpenAPI document. Playwright end-to-end tests against staging. Property tests for the manifest validator and the gate rules. Provider conformance tests against a real AWS development account. At least 80% line coverage overall and 90% in the gate, authorisation, tenancy, sign-off and pipeline code, measured in CI.
- **Infrastructure.** Everything is code. No console changes outside the bootstrap runbook. Plans are posted on pull requests, and applies run only from the pipeline. Schedule drift detection. Tag every resource with its environment and owner. Set a budget alert in every account.
- **Delivery.** Trunk-based development with small pull requests and conventional commits. Build once, then promote the same image digest from dev to staging to production. Use the ECS deployment circuit breaker with automatic rollback. Production deploys need the owner's approval in a GitHub environment.
- **Observability.** Every service ships traces, request-rate, error and latency metrics, structured logs with request and workspace ids, alarms that link to a runbook, and a dashboard.
- **Docs.** A README with one-command local setup. Decision notes in `docs/decisions`. Runbooks in `docs/runbooks`. A `SECURITY.md`.

## 5. Security requirements

Security outranks speed and convenience in every phase. The platform runs strangers' code and holds customers' data and secrets. Treat a bypass of tenant isolation or of human sign-off as the worst possible defect.

- **Standards.** Build to the current OWASP ASVS at Level 2, and at Level 3 for sign-in, tenant separation, the gate, sign-off and the deploy pipeline. Check the work against the OWASP Top 10, the OWASP API Security Top 10 and the CIS AWS Foundations Benchmark. Design so that a later SOC 2 audit is possible. Never claim a certification the platform does not hold.
- **Threat model.** Write `docs/threat-model/` in Phase 0 using STRIDE, starting from the plan's main threats table. Update it at the start of every phase, before code is written. Map each threat to a control and a test.
- **Accounts and access.** Use separate AWS accounts for management, log archive, security tooling, the control plane (dev, staging, production) and workloads (dev, production), under AWS Organizations with service control policies. People sign in through IAM Identity Center with MFA. No IAM users and no long-lived access keys anywhere. CI assumes roles through OIDC. Every role is least privilege and scoped to named resources.
- **Detection.** From Phase 0, run an organisation-wide CloudTrail into the log archive account, plus GuardDuty, Security Hub, AWS Config and IAM Access Analyzer, with alerts routed to the owner.
- **Network.** Databases and services sit in private subnets. Only CloudFront and the load balancer are reachable from the internet. Security groups allow named flows only. Use VPC endpoints for AWS services. Sandbox egress goes through an allow-list. Customer apps follow the plan's isolation rules.
- **Data.** TLS 1.2 or later on every hop. KMS encryption at rest for RDS, S3, SQS, logs and infrastructure state. S3 Block Public Access at account level, and bucket policies that refuse requests without TLS. Backups count only after you have run a restore from them.
- **Tenancy.** Row-level security on every workspace-scoped table. Each request runs in a transaction that sets the workspace as a transaction-local setting, which the policies read. The application's database role does not own tables and cannot bypass row-level security. It has insert and select only on the audit, gate-decision and sign-off tables. Migrations run under a separate role. Every endpoint has a test proving that one workspace cannot read or change another's data.
- **Authentication and authorisation.** MFA is mandatory for platform admins and reviewers. Tokens never reach browser JavaScript. The browser holds only a Secure, HttpOnly, SameSite cookie. The API validates signature, issuer, audience, expiry and token use on every request. Authorisation is deny by default, and a route cannot be registered without declaring the permission it requires.
- **Application.** Validate all input at the boundary, with size limits. Parameterised queries only. A Content Security Policy, HSTS and the other standard security headers. CSRF protection on cookie-authenticated routes. Rate limits on every public endpoint. Verified signatures and replay protection on every webhook. Protection against server-side request forgery wherever the platform fetches a URL, above all in the preview proxy. Errors never leak internals. `#![forbid(unsafe_code)]` in every crate, and no `unwrap`, `expect` or panic on a request path.
- **Secrets.** Only in Secrets Manager. Never in the repository, logs, prompts, model calls, CI output or a committed environment file. For customer secrets, follow the plan's Secrets and API keys section: the deploy role can write a customer secret and cannot read it.
- **Supply chain.** Commit lockfiles. Run advisory, licence and dependency checks on every pull request (cargo-deny, cargo-audit, an OSV scan for npm). Enable automated update pull requests. Pin GitHub Actions to full commit SHAs. Ship minimal, non-root container images with a read-only root filesystem. Scan every image, produce an SBOM per build, sign images, and verify the signature in the deploy step. Make ECR tags immutable.
- **The agent.** Treat everything the coding agent reads as untrusted input. Customer text, repository contents, web pages and tool output can all carry injected instructions. The agent receives no cloud credentials and no production access. Customer code never runs in the control plane.
- **Audit.** Record who asked, what changed, what the gate decided, who signed off and what deployed, in append-only tables. Logs are structured and hold no secrets and no personal data beyond ids.
- **Verification.** Static analysis, secret scanning, dependency audit, image scanning and infrastructure-code scanning run in CI and block a merge on any high or critical finding. A dynamic scan runs against staging from Phase 4. An outside engineer reviews tenant separation, sign-in, billing, the gate and the pipeline before public launch.

## 6. Hard rules from the plan

These fifteen rules are constraints. They override speed and convenience.

1. Customer code never runs in the control plane.
2. One road to production: the deploy pipeline, and nothing passes it without a gate decision.
3. A sign-off binds to one commit. Any new commit voids it.
4. The agent holds no production access.
5. An app's runtime identity reaches only what its manifest declares.
6. Tenants are separated at five levels: account, compute, network, identity and data.
7. The manifest and app code never name a cloud.
8. Everything is recorded in an append-only audit log.
9. Every release can return to the previous image, and database changes stay compatible with it.
10. Fail closed: if the gate, a scanner or the classifier errors, the change is critical.
11. The interface says when a person is reviewing. Human work is never presented as AI.
12. Customers never need to read code, a diff or cloud terminology.
13. A change that adds a paid resource shows its monthly cost before it ships.
14. Login, payments, email, SMS and file uploads are pre-built, reviewed modules. The agent composes them and does not rewrite them.
15. Secrets live in the secret store only.

## 7. Phases and gates

Build in this order. The scope of each phase is its checklist in the plan's Build roadmap, built on the stack in this brief. A phase is complete only when every gate statement is true and the definition of done in section 8 is met.

| Phase | Goal | Gate |
| --- | --- | --- |
| 0. Foundations | A secure, automated base that every later phase builds on | See the Phase 0 list below |
| 1. Walking skeleton | A customer can create a project, describe a change and see it in a live preview | Starting from sign-up, a tester adds a feature to the template app through chat and sees it working in the preview, with no step outside the product |
| 2. Pipeline and hosting on AWS | A change reaches production on AWS and can be rolled back | The AWS conformance tests pass, except email, queue and schedule. A deliberately broken release rolls back by itself. The isolation tests pass |
| 3. Gate and human review | No critical change reaches production without a recorded sign-off | Every seeded critical change in the gate test suite reaches T2. A direct push to main is refused. A new commit voids a sign-off. The audit log reconstructs one change from request to release |
| 4. Private beta | Ten to twenty real customers building and hosting real apps | Beta customers have live apps. The six unit-economics numbers are measured and prices are set. No isolation or data-loss incident is unresolved |
| 5. Business tier | More capabilities, the customer's own GitHub, and dedicated accounts | A Business-tier customer runs in a dedicated account with their own repository. The handoff test passes. A contract reviewer has completed real reviews |
| 6. Azure provider | The same repository and manifest deploy to Azure | The conformance tests pass on Azure with the same reference repository. The isolation tests pass. A beta customer runs on Azure |
| 7. Own cloud and public launch | The Enterprise tier and general availability | Every item on the security checklist is ticked. The outside review has no open high-severity finding. A lawyer has approved the warranty |

Additions from the plan's Proposed additions that are in scope:

- Phase 0: three time-boxed spikes (item 6 below)
- Phase 1: an agent evaluation suite, a fixed set of build tasks that reports success rate, cost and time whenever a prompt, model or template changes
- Phase 2: an emergency pause for any app, and rate limits plus a web application firewall in front of every app
- Phase 4: fleet security updates

Every other proposed addition is out of scope until the owner accepts it by number. Do not start Phase 6 until the owner tells you to.

Stack choice adds to the gates:

- Phase 1: both frontend templates build and run in the preview. The stack recommendation works at project creation. The evaluation suite runs on every template and includes recommendation cases.
- Phase 2: the pipeline deploys both frontend kinds, static files to S3 behind CloudFront and Next.js as a container. The conformance and isolation tests pass for both.
- Phase 3: the gate test suite includes seeded critical changes in Next.js server code.
- Phase 5: the second backend joins the menu and the rubric.

Environments: customer apps use the workloads production account from Phase 2. The production control-plane environment is stood up at the start of Phase 4. Until then, staging is the highest control-plane environment.

Some checklist items belong to the owner: finding paying customers, legal documents, pricing, recruiting reviewers and the warranty. Do not attempt them. List each one in the phase report as done or open, as the owner tells you.

### Phase 0 in full

1. Ask the owner the questions in section 10 and record the answers. Write decision notes for the stack in this brief and for each difference from the plan.
2. Scaffold the monorepo: Cargo and pnpm workspaces, toolchain pins, formatters, linters, pre-commit hooks, `CODEOWNERS`, a pull request template, branch protection and a task runner with `dev`, `test` and `lint` commands.
3. Split the plan into `docs/plan/`, one file per section, without changing its words. Write `AGENTS.md`, condensing sections 2 to 9 of this brief so that every later session loads the rules. Keep this brief at `docs/BRIEF.md`.
4. Write the first threat model and a table that maps the security requirements to the phase that delivers each one.
5. Bootstrap AWS. Write `docs/runbooks/aws-bootstrap.md` for the few steps the owner must do by hand. Then build with OpenTofu: the state backend, KMS keys, OIDC deploy roles, service control policies, budgets, CloudTrail, GuardDuty, Security Hub, AWS Config and one VPC per environment.
6. Run three spikes, each time-boxed to two days, in throwaway code, with findings written down: how often the agent completes a fixed set of tasks on the Actix backend with each frontend; how fast a preview starts in the sandbox; and whether the worker can apply and destroy a per-app stack in the workloads development account.
7. Build CI: build, test, lint and scan for Rust, TypeScript and infrastructure code, with an SBOM, a signed image and an infrastructure plan on every pull request.
8. Build CD to dev and staging, and prove it with a thin slice: the API answers `/readyz` after reaching the database, the web app renders a page from an authenticated API call, and the worker handles one SQS message. The slice runs on the real stack: ECS, ALB, CloudFront with WAF, RDS, S3, SQS, Secrets Manager and Cognito.
9. Add the observability baseline: logs, traces, metrics, alarms and one dashboard, with alerts reaching the owner.
10. Write the phase report.

Phase 0 gate:

- A pull request runs every check automatically, and a failing check blocks the merge.
- A merge to main reaches staging with no manual step.
- A deliberately broken deploy rolls back by itself.
- No long-lived cloud key exists anywhere. Security Hub shows no unaddressed critical or high finding.
- The spike findings are written down, and the owner has decided whether any changes the plan.
- The decisions are recorded, and the owner's Phase 0 tasks from the plan are listed as done or open.

## 8. Definition of done for every phase

A phase is done only when all of this is true.

1. Every checklist item is fully implemented. Merged code holds no placeholder, stub, mock of a real integration, disabled test or TODO. If something must be deferred, the owner approves it in writing and the phase report lists it.
2. Every CI check is green on main: formatting, lints, type checks, tests, coverage thresholds, builds and all scans.
3. The work is deployed to staging through the pipeline, and the end-to-end tests pass there.
4. Each gate statement is proven by an automated test where one is possible, and by a written demo script otherwise.
5. The threat model is current. No high or critical security finding is open. Every new endpoint has authorisation tests, including a cross-tenant negative test.
6. New components have logs, metrics, traces, alarms and a runbook.
7. Rollback has been exercised for the phase's deploys and migrations.
8. The README, decision notes, plan copy and OpenAPI document are up to date.
9. `docs/phases/phase-N-report.md` exists. It says what was built, how each gate statement was verified with the command and its result, what was skipped and why, and the known risks.
10. The owner has reviewed the critical code and has written "Phase N approved" in the report. Until then, stop and wait. Do not start the next phase.

## 9. How you work

- Start every session by reading `AGENTS.md`, `CURRENT_MILESTONE.md` and the plan sections the milestone names. End every session by updating `CURRENT_MILESTONE.md` with what is done, what is next and what is blocked.
- Before each phase, write `docs/phases/phase-N-plan.md`: milestones of a few days each with acceptance criteria, the threats the phase adds, and the tests that will prove the gate. The owner approves it before you write code.
- Never push to main. Open pull requests. Any pull request that touches tenant separation, sign-in, billing, the deploy pipeline, the safety gate, IAM or network rules waits for the owner's review, enforced by `CODEOWNERS`. Others may merge when every check passes.
- Stop and ask the owner before anything that spends beyond the development budget, touches production credentials, deletes data or resources, creates an AWS account, changes DNS, buys something, requests a quota or cannot be undone.
- When a requirement is unclear or two sources conflict, ask. Do not invent requirements, and do not guess.
- Never weaken a check to make it pass. Do not lower a threshold, skip a test, add a lint exception or widen an IAM policy without the owner's approval and a decision note.
- Rent before you build. Use a managed AWS service wherever one fits.
- Report honestly. Never say something works unless you ran it. Say plainly when a check could not be run, and why.

## 10. Start here

Your first reply should contain three things and nothing built yet:

1. Confirmation that you have read this brief and the plan, with any contradiction you found between them.
2. These questions for the owner: the product and repository name; the GitHub organisation; whether an AWS organisation already exists; the first AWS region; the domain name; the monthly development budget; the email address for alerts; and where the Anthropic and Stripe credentials will be stored. Credentials go straight into Secrets Manager and are never pasted into chat.
3. A draft of `docs/phases/phase-0-plan.md`.

Create nothing in AWS until the owner has answered.
