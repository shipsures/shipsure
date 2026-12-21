## Build roadmap

> **Amended 2026-12-19 ([0029](../decisions/0029-demo-build-one-free-account.md)):** until Shipsure returns to an AWS organisation, everything is built as a demo in one AWS account on the Free plan. Phase 0 steps and the gate below are adjusted where marked. Returning to the multi-account organisation ([0008](../decisions/0008-aws-account-structure.md)) is a precondition for Phase 2.
>
> **Rewritten 2026-12-18 to follow `docs/BRIEF.md` §7.** Includes the stack-choice gates, the in-scope proposed additions ([0009](../decisions/0009-proposed-additions-in-scope.md)), the brief's Phase 0 ([0010](../decisions/0010-phase-0-scope.md)), the account set ([0008](../decisions/0008-aws-account-structure.md)) and the Swedish-market items ([0012](../decisions/0012-swedish-market-first.md)). Original wording in the owner's private copy (`private/archive/`, not in the repository). Live phase status is in `docs/phases/ROADMAP.md`.

Eight phases take the platform from an empty repository to public launch. Each phase ends at a gate: statements that must all be true, together with the definition of done in `AGENTS.md`, before the next phase starts.

*Diagram: Human sign-off lands in Phase 3; Azure follows in Phase 6 (roadmap · 8 phases, each with a gate)*

| Phase | Goal | Gate (summary) |
| --- | --- | --- |
| 0. Foundations | A secure, automated base that every later phase builds on | Checks block merges; merge reaches staging unattended; broken deploy rolls back; no long-lived keys; Security Hub clean |
| 1. Walking skeleton | A customer can create a project, describe a change and see it in a live preview | Sign-up → feature through chat → working preview, with no step outside the product |
| 2. Pipeline and hosting on AWS | A change reaches production on AWS and can be rolled back | Conformance (minus email, queue, schedule) and isolation pass; broken release rolls back |
| 3. Gate and human review | No critical change reaches production without a recorded sign-off | Seeded critical changes reach T2; direct push refused; new commit voids sign-off; audit reconstructs a change |
| 4. Private beta | Ten to twenty real customers building and hosting real apps | Live beta apps; six numbers measured, prices set; no open isolation or data-loss incident |
| 5. Business tier | More capabilities, the customer's own GitHub, dedicated accounts | Dedicated-account customer with own repo; handoff test; real contract reviews |
| 6. Azure provider | The same repository and manifest deploy to Azure | Azure conformance and isolation pass; a beta customer on Azure |
| 7. Own cloud and public launch | The Enterprise tier and general availability | Security checklist complete; no open high finding from outside review; lawyer-approved warranty |

How phases work:

- Phases run strictly in order. Before any code in a phase, update the threat model, then write `docs/phases/phase-N-plan.md` (milestones of a few days each with acceptance criteria, the threats the phase adds, the tests that prove the gate). The owner approves it.
- A phase is complete only when the owner writes "Phase N approved" in `docs/phases/phase-N-report.md`.
- Items marked **(Owner)** are never attempted by the agent: finding customers, legal documents, pricing, recruiting reviewers, the warranty, purchases. They are listed as done or open in the phase report.
- **Phase 6 does not start until the owner says so.**
- Environments: customer apps use the workloads production account from Phase 2. The production control-plane environment is stood up at the start of Phase 4. Until then, staging is the highest control-plane environment.
- Durations are rough estimates for one developer working full-time with AI coding tools. Part-time work roughly doubles them. The development budget ([0013](../decisions/0013-development-budget.md)) shapes how environments run.

### Phase 0: Foundations (about 5 to 7 weeks)

Goal: a secure, automated base that every later phase builds on. Detailed plan: `docs/phases/phase-0-plan.md`.

- [ ] Ask the owner the brief's questions and record the answers. Write decision notes for the stack and for each difference from the plan.
- [ ] Scaffold the monorepo: Cargo and pnpm workspaces, toolchain pins, formatters, linters, pre-commit hooks, `CODEOWNERS`, a pull request template, branch protection and a task runner with `dev`, `test` and `lint`.
- [ ] Split the plan into `docs/plan/`, write `AGENTS.md`, keep the brief at `docs/BRIEF.md`.
- [ ] Write the first threat model and a table mapping each security requirement to the phase that delivers it.
- [ ] Bootstrap AWS: `docs/runbooks/aws-bootstrap.md` for the owner's manual steps, then OpenTofu for the state backend, KMS keys, OIDC deploy roles, service control policies, budgets, CloudTrail, GuardDuty, Security Hub, AWS Config and one VPC per environment. *(Demo, 0029: one account; permissions boundaries instead of SCPs; CloudTrail alerts, Config rules and CI policy checks instead of GuardDuty, Security Hub and Access Analyzer.)*
- [ ] Three spikes, two days each, throwaway code, findings written down: agent task success on the Actix backend with each frontend; preview start time in the sandbox; worker apply and destroy of a per-app stack in the workloads development account *(demo, 0029: in a throwaway VPC in the one account)*.
- [ ] CI: build, test, lint and scan for Rust, TypeScript and infrastructure code, with an SBOM, a signed image and an infrastructure plan on every pull request.
- [ ] CD to dev and staging, proven by a thin slice: the API answers `/readyz` after reaching the database, the web app renders a page from an authenticated API call, and the worker handles one SQS message, on ECS, ALB, CloudFront with WAF, RDS, S3, SQS, Secrets Manager and Cognito.
- [ ] Observability baseline: logs, traces, metrics, alarms and one dashboard, with alerts reaching the owner.
- [ ] Phase report.
- [ ] **(Owner)** ~~Create the AWS organisation and member accounts~~ Sign up for one AWS account on the Free plan by the bootstrap runbook (0029). Buy the domain.
- [ ] **(Owner)** Sell the service by hand to at least three paying customers, review their critical changes personally, and log for every change whether it was critical, why, and how long the review took.

Gate:

- A pull request runs every check automatically, and a failing check blocks the merge.
- A merge to main reaches staging with no manual step.
- A deliberately broken deploy rolls back by itself.
- No long-lived cloud key exists anywhere. Security Hub shows no unaddressed critical or high finding. *(Demo, 0029: AWS Config rules compliant and Checkov and Access Analyzer policy validation pass, since Security Hub is not available on the Free plan.)*
- The spike findings are written down, and the owner has decided whether any changes the plan.
- The decisions are recorded, and the owner's Phase 0 tasks are listed as done or open.

### Phase 1: Walking skeleton (4 to 6 weeks)

> **Amended 2026-12-21** ([0033](../decisions/0033-phase-1-free-build.md)): on the Free plan demo, the items that need model tokens (the agent, token metering, the evaluation suite) come last and wait for the owner's token budget; sandboxes run in the one account for invited testers only.

Goal: a customer can create a project, describe a change and see it in a live preview.

- [ ] Control-plane database with workspaces, users, memberships, projects, sessions and messages, under row-level security with cross-tenant tests.
- [ ] Sign-in with Cognito and workspace creation.
- [ ] Three templates: `backend-rust-actix` with the `auth` module, the `local` SDK back end, tests and `AGENTS.md`; `frontend-react-static`; `frontend-nextjs`.
- [ ] Stack recommendation at project creation from `templates/stack-rubric.yaml`, recorded in the audit log.
- [ ] GitHub App that creates a repository from the templates in the platform organisation.
- [ ] `create_sandbox` on AWS: start a session, clone the repository, run the app, expose a preview through an authenticated proxy with SSRF protection.
- [ ] The agent running in the sandbox behind the model proxy, committing checkpoints to a working branch.
- [ ] Builder interface in Swedish (English second): chat, streamed progress, live preview, undo to a checkpoint.
- [ ] Key-like text in chat is detected and blocked before it reaches the model.
- [ ] Token metering per session.
- [ ] Agent evaluation suite: a fixed set of build tasks, in Swedish and English, on every template, including stack-recommendation cases, reporting success rate, cost and time whenever a prompt, model or template changes.

Gate: starting from sign-up, a tester adds a feature to the template app through chat and sees it working in the preview, with no step outside the product. Both frontend templates build and run in the preview. The stack recommendation works at project creation. The evaluation suite runs on every template and includes recommendation cases.

### Phase 2: Pipeline and hosting on AWS (6 to 8 weeks)

Goal: a change reaches production on AWS and can be rolled back. Customer apps run in the workloads production account in `eu-north-1`.

Precondition (0029): Shipsure is back on a multi-account AWS organisation (0008) before this phase hosts any customer app.

- [ ] Manifest schema, validator (with property tests) and catalog entries for `services`, `web` (both kinds), `database`, `storage`, `secrets` and `env`.
- [ ] AWS provider for the shared model: `validate_target`, `bootstrap_target`, `plan_app`, `apply_app` and `destroy_app`, with the per-app OpenTofu module and one state per app.
- [ ] `build_image`, `run_migrations`, `release` and `rollback`, using the deployment circuit breaker.
- [ ] Both frontend kinds deploy: static files to S3 behind CloudFront, Next.js as a container.
- [ ] Platform SDK `aws` back end for storage and secrets.
- [ ] Secure secret field, write-only storage in Secrets Manager, injection and forced restart.
- [ ] Change requests: publishing from the builder opens a pull request, and a merge triggers the pipeline.
- [ ] Snapshot before migration, and the migration linter.
- [ ] A platform subdomain with HTTPS for every app.
- [ ] Release history and one-click rollback in the dashboard.
- [ ] Emergency pause for any app.
- [ ] Rate limits and a web application firewall in front of every app.
- [ ] Isolation tests: an app cannot reach another app, another app’s data, or any resource outside its manifest.

Gate: the AWS conformance tests pass for both frontend kinds, except email, queue and schedule. A deliberately broken release rolls back by itself. The isolation tests pass for both frontend kinds.

### Phase 3: Gate and human review (6 to 8 weeks)

Goal: no critical change reaches production without a recorded sign-off.

- [ ] Rules engine with the Layer 1 rules, versioned as data, with property tests.
- [ ] Scanner runners for secrets, code patterns, dependencies and migrations.
- [ ] AI classifier with recorded versions.
- [ ] Gate decision records and the `platform/gate` status check.
- [ ] Branch protection on every repository.
- [ ] Reviewer portal with mandatory MFA: queue, review view, checklists and actions.
- [ ] Sign-off records with signatures, and the `platform/sign-off` status check.
- [ ] The request-changes loop back to the agent.
- [ ] Customer-facing status and explanations in plain Swedish.
- [ ] Audit log across builder, gate, review and deploy.
- [ ] Gate rules for secrets.
- [ ] The remaining launch modules: `payments`, `uploads` and `audit`.
- [ ] Gate test suite with seeded critical changes, including Next.js server code: middleware, route handlers, server actions and the configuration file.

Gate: every seeded critical change in the gate test suite reaches T2. A direct push to main is refused. A new commit voids a sign-off. The audit log reconstructs one change from request to release.

### Phase 4: Private beta (6 to 8 weeks)

Goal: ten to twenty real customers, Swedish agencies and freelancers first, building and hosting real apps.

- [ ] Production control-plane environment, with production deploys approved by the owner in a GitHub environment.
- [ ] Stripe billing in SEK with Swedish VAT, tiers, AI credits and usage metering.
- [ ] Custom web domains.
- [ ] Email on SES with tenants, the `email` module (Swedish templates) and custom email domains. Request SES production access at the start of the phase, with the owner's approval.
- [ ] Monitoring, alerts and the incident runbook.
- [ ] Every security checklist item that does not depend on a later phase, and a dynamic security scan against staging.
- [ ] Fleet security updates: automatic change requests for base-image, dependency and module patches across every app, through the same gate.
- [ ] Trust page.
- [ ] Measure the six unit-economics numbers.
- [ ] **(Owner)** Legal documents under GDPR: terms, privacy policy, data processing agreement, reviewer agreement; data-processing terms with the model provider.
- [ ] **(Owner)** Onboard the beta customers, and move the Phase 0 customers onto the platform.
- [ ] **(Owner)** Set prices. Draft warranty terms with a lawyer.

Gate: beta customers have live apps. The six numbers are measured and prices are set. No isolation or data-loss incident is unresolved.

### Phase 5: Business tier (about 8 weeks)

Goal: more capabilities, the customer’s own GitHub, and dedicated accounts.

- [ ] `queues` and `schedules` capabilities with SDK support.
- [ ] `sms` capability, the `sms` module and the sender onboarding flow, following Swedish sender rules (checked against current AWS documentation first).
- [ ] Repositories in the customer’s GitHub account, including transfer on upgrade.
- [ ] Pull requests from the customer’s developers through the same gate.
- [ ] Dedicated AWS accounts: creation, bootstrap and handoff by transfer. Each account creation and quota request needs the owner's approval.
- [ ] TypeScript on Node.js joins the backend menu and the rubric, with its decision note, template, tests and reviewer checklist.
- [ ] Onboarding for contract reviewers, with payment per review. **(Owner)** recruits them.
- [ ] Handoff test: a developer who has never seen the platform runs and deploys an exported app using only its README.

Gate: a Business-tier customer runs in a dedicated account with their own repository. The handoff test passes. A contract reviewer has completed real reviews.

### Phase 6: Azure provider (8 to 10 weeks)

Goal: the same repository and manifest deploy to Azure. **Starts only when the owner says so.**

- [ ] Confirm every unlinked row of the service mapping against current Azure documentation, choosing a Swedish or nearby EU Azure region.
- [ ] Azure provider in `crates/providers/azure` for the shared model: one environment per customer, Container Apps, PostgreSQL, Blob Storage, Key Vault and managed identities.
- [ ] Build sandbox on dynamic sessions with a custom container.
- [ ] Release and rollback on revisions.
- [ ] Platform SDK `azure` back end for storage, queue, email, SMS and secrets.
- [ ] Email and SMS on Azure Communication Services, with the domain and registration flows.
- [ ] Azure cost estimates in manifest plans.
- [ ] Environment quota increases requested, with the owner's approval.

Gate: the conformance tests pass on Azure with the same reference repository. The isolation tests pass. A beta customer runs on Azure.

### Phase 7: Customer’s own cloud and public launch (6 to 8 weeks)

Goal: the Enterprise tier and general availability.

- [ ] AWS onboarding by launch link, with a scoped role and external ID.
- [ ] Azure onboarding by Lighthouse template.
- [ ] Drift checks, on a schedule and before each deploy.
- [ ] Outside security review complete and its findings fixed.
- [ ] Database restore drill and incident rehearsal complete.
- [ ] Public documentation in Swedish and English, pricing page and support process.
- [ ] **(Owner)** Final warranty terms, with exclusions and cap, approved by a lawyer.

Gate: every item on the security checklist is ticked. The outside review has no open high-severity finding. A lawyer has approved the warranty.

### After launch

Cache and AI capabilities, the custom infrastructure escape hatch, Python with FastAPI as a third backend, staging environments, an insurer-backed warranty, other Nordic markets, and compliance work for regulated customers. Each needs a decision note before work starts.
