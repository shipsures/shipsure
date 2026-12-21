## Technology choices

> **Rewritten 2026-12-18 to follow `docs/BRIEF.md` §2.** Decisions [0001](../decisions/0001-platform-stack.md)–[0007](../decisions/0007-repository-layout-and-provider-trait.md), [0012](../decisions/0012-swedish-market-first.md), [0014](../decisions/0014-region-eu-north-1.md). Original wording in the owner's private copy (`private/archive/`, not in the repository).

The platform runs on AWS in `eu-north-1` (Stockholm). Every backend service is Rust with Actix Web, and the web app is Next.js. Generated apps launch on Rust with Actix Web, with a static React or Next.js frontend that the customer chooses from the agent's recommendation. The owner is the first reviewer and reviews Rust with the most confidence.

### Fixed by the owner

- AWS as the cloud
- Rust with Actix Web for every backend service
- Next.js for the web app
- PostgreSQL on Amazon RDS
- Amazon S3 for object storage

### Platform defaults

Change one only through a decision note the owner approves.

| Area | Choice |
| --- | --- |
| Backend runtime | Stable Rust pinned in `rust-toolchain.toml`, Tokio, one Cargo workspace |
| Data access | SQLx with compile-time-checked queries and versioned migrations |
| API contract | OpenAPI generated from the code (utoipa), a TypeScript client generated from it, errors as problem details (RFC 9457), routes under `/v1` |
| Web | Next.js App Router, TypeScript in strict mode, Tailwind CSS with shadcn/ui, TanStack Query, Zod, pnpm workspace; Swedish first, English second |
| Compute | ECS on Fargate for `api`, `worker` and `web` (Next.js standalone output), in private subnets behind an Application Load Balancer |
| Edge | CloudFront with AWS WAF, Route 53, ACM certificates |
| Database | RDS for PostgreSQL: Multi-AZ in production, encrypted, TLS required, automated backups with point-in-time recovery, deletion protection |
| Object storage | S3 with Block Public Access, KMS encryption, versioning and lifecycle rules |
| Jobs | SQS with dead-letter queues, fed by a transactional outbox table. EventBridge Scheduler for timed work |
| Sign-in | Amazon Cognito, OIDC authorization code flow with PKCE. Sessions are held server-side by the API; the web app holds no tokens (Amended 2026-12-18, [0027](../decisions/0027-sessions-held-by-the-api.md)) |
| Secrets and keys | Secrets Manager and KMS customer managed keys |
| Infrastructure code | OpenTofu modules. State in S3 with locking and encryption, one state per environment and one per customer app |
| CI/CD | GitHub Actions. AWS access only through OIDC roles |
| Telemetry | OpenTelemetry traces, metrics and structured JSON logs, exported to CloudWatch |
| Build sandboxes | Amazon Bedrock AgentCore Runtime, behind the provider interface |
| Coding agent | A model-neutral agent framework in a small TypeScript runner that executes only inside sandboxes and reaches models through the platform's proxy; the model is a proxy setting, chosen by the evaluation suite (Amended 2026-12-21, [0033](../decisions/0033-phase-1-free-build.md); was the Claude Agent SDK) |
| Model access | Calls leave the sandbox through a platform proxy. API keys never enter a sandbox, and usage is metered per customer |
| Git host | GitHub through one GitHub App |
| Payments | Stripe Billing, prices in SEK |
| Platform email | Amazon SES |
| Gate scanners | Semgrep, gitleaks and an OSV-based dependency audit |

Use the latest stable release of each tool when it is added, pin it exactly and commit the lockfiles. Never rely on memory for versions, API shapes, prices or quotas. Before adopting any tool or crate, confirm that it is actively maintained.

### Generated apps

| Area | Choice |
| --- | --- |
| Backend | Rust with Actix Web and SQLx at launch. TypeScript on Node.js joins in Phase 5, Python with FastAPI after launch |
| Frontend | Static React (`web.kind: static`) or Next.js with server rendering (`web.kind: server`), both at launch |
| Database | PostgreSQL for every app |
| Packaging | One container image per backend service, plus one for a Next.js frontend |
| Cloud access from app code | Only through the platform SDK |

### How the stack is chosen

- **Recommend, then let the customer decide.** At project creation the agent reads the customer's description and asks at most three plain-language questions. It recommends one option with a one-sentence reason, the monthly cost difference and the alternative. The customer accepts or picks the other. The technical name appears as a detail, never as the question.
- **Rules as data.** The recommendation follows a versioned rubric in `templates/stack-rubric.yaml`. Next.js when the app has public pages that must be found by search engines, shared as links or loaded fast by anonymous visitors, such as a storefront or a content site. Static React when the app sits behind a login, such as an internal tool, a dashboard or a client portal. Static React when the answers do not settle it, because it costs less and exposes less.
- **Honest limits.** The agent recommends only what the menu holds. While the menu has one backend, it says so plainly instead of presenting a choice.
- **Recorded.** The choice, the reasons and the rubric version go into the audit log. The manifest carries the result in `services.<name>.runtime` and `web.kind`.
- **Changing later.** A change of stack on an existing app is a migration. It is always critical in the gate.
- **Every option is first-class.** An option joins the menu only when its template passes the same template, conformance, isolation and evaluation tests as the others and has a reviewer checklist. Adding an option needs a decision note, and the owner must be able to review code written in it.

A Next.js frontend adds server-side code, so it carries extra rules:

- It calls only the app's own backend API. It never reaches the database, a secret or a cloud service directly.
- Session handling comes from a pre-built, reviewed module.
- Middleware, route handlers, server actions and the Next.js configuration file are always critical in the gate.
- It runs as its own container, which costs more than static hosting. Show that cost before the customer commits.

Every stack shares one repository layout, one manifest format and the same pre-built modules. Reviewers then always know where login and payment code lives, whatever the language.

### Rented and built

| Rented from a provider | Built by the platform |
| --- | --- |
| Build sandboxes | Builder interface |
| App hosting, databases, storage, queues | Orchestrator and agent harness |
| Email and SMS delivery | Gate and reviewer portal |
| Git hosting | Deploy pipeline and provider adapters |
| Payments | Manifest, app templates and platform SDK |
