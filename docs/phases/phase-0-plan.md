# Phase 0 plan: Foundations

- Status: **Approved by the owner 2026-12-18.** Nothing is created in AWS until the cost estimate (`phase-0-cost.md`) is accepted and the AWS organisation exists.
- **Amended 2026-12-19 ([0029](../decisions/0029-demo-build-one-free-account.md)):** the organisation was closed. Phase 0 is built as a demo in **one AWS account on the Free plan**. M0.4 and M0.5 are redone for one account; M0.6, M0.8 and the gate adapt as marked below. Work already done in M0.7 and M0.8 (CI, images, signing, the deploy pipeline, the thin-slice code) stays.
- Source of scope: `docs/BRIEF.md` §7 "Phase 0 in full" (decision 0010)
- Goal: a secure, automated base that every later phase builds on.

## Owner inputs

Answered 2026-12-18 ([0011](../decisions/0011-owner-answers-phase-0.md)) unless marked open.

| # | Question | Answer | Blocks |
| --- | --- | --- | --- |
| Q1 | Product and repository name | **Shipsure**, repository `shipsure` ([0015](../decisions/0015-product-name-shipsure.md)); owner checks trademarks, buys `shipsure.se` | M0.2 |
| Q2 | GitHub organisation | `shipsures`, repository `shipsures/shipsure` | M0.2, M0.7 |
| Q3 | AWS organisation | ~~Owner creates it~~ **No organisation for the demo**: one Free plan account ([0029](../decisions/0029-demo-build-one-free-account.md)) | M0.4 |
| Q4 | First AWS region | `eu-north-1` ([0014](../decisions/0014-region-eu-north-1.md)); AgentCore check in M0.6 | M0.4, M0.5 |
| Q5 | Domain | Not bought yet; owner buys it once the name is chosen; DNS in Route 53 | M0.5, M0.8 |
| Q6 | Development budget | About USD 60/month, ephemeral environments (option A, [0013](../decisions/0013-development-budget.md)); **on the Free plan about USD 15/month of credits** ([0029](../decisions/0029-demo-build-one-free-account.md)) | M0.5, M0.6, M0.8 |
| Q7 | Alert email | the owner's alert address (`ALERT_EMAIL`) | M0.4, M0.9 |
| Q8 | Anthropic and Stripe credentials | AWS Secrets Manager, entered by the owner | M0.6, later phases |
| Q9 | First customer segment | Swedish agencies and freelancers | Owner tasks |
| Q10 | Token budget for spikes and the eval suite (not covered by the AWS budget) | **Open** | M0.6 |

### Budget constraint

At about USD 60 a month, the dev and staging environments cannot run the full stack around the clock. The owner chose **option A** ([0013](../decisions/0013-development-budget.md)): cheap foundations always on, `staging` created by the pipeline on merge and destroyed after its tests, `dev` up only while in use, single-AZ and smallest sizes outside production, and no NAT gateway. The estimate from the official AWS Price List is in [phase-0-cost.md](phase-0-cost.md): about USD 34–53 a month, plus 7–12 once for the spikes.

## Milestones

Estimates assume one developer full-time with AI tools. The plan estimated 2–4 weeks for its Phase 0; this scope is larger (decision 0010). Working estimate: **5–7 weeks**, dominated by M0.5 and M0.8.

| ID | Milestone | Brief step | Depends on | Estimate |
| --- | --- | --- | --- | --- |
| M0.1 | Decisions, documentation and cost estimate | 1, 3 | Q1, Q6 | 1–2 days (mostly done) |
| M0.2 | Monorepo scaffold | 2 | M0.1, Q1, Q2 | 2–3 days |
| M0.3 | Threat model v0 and security-requirements map | 4 | M0.1 | 2 days |
| M0.4 | AWS bootstrap: owner's manual steps + runbook (**redo for one Free plan account**) | 5 | Q3–Q7 | 1 hour (owner time) |
| M0.5 | AWS foundations in OpenTofu (**redo for one account**) | 5 | M0.2, M0.4 | 2–3 days |
| M0.6 | Three spikes (2 days each, throwaway code) | 6 | M0.5, Q8, Q10 | 6 days |
| M0.7 | CI | 7 | M0.2, M0.5 (OIDC roles) | 3–4 days |
| M0.8 | CD to dev and staging + thin slice | 8 | M0.5, M0.7 | 6–8 days |
| M0.9 | Observability baseline | 9 | M0.8 | 2–3 days |
| M0.10 | Phase report | 10 | all | 1 day |

M0.3 and M0.6 can run in parallel with M0.7.

---

### M0.1 Decisions and documentation

Deliverables
- Decision notes for the stack and every plan difference (0001–0010 written; add notes for owner answers).
- Plan split into `docs/plan/` with amendments, brief at `docs/BRIEF.md`, `AGENTS.md`, `CLAUDE.md`, `CURRENT_MILESTONE.md`, `docs/phases/ROADMAP.md`, this plan.

Acceptance
- Every difference between brief and plan has an Accepted decision note and an "Amended" line in the plan copy.
- The split plan was word-identical to the original before amendments (verified by script on 2026-12-18); the untouched original is kept in the owner's private copy (`private/archive/`, not in the repository), and every later change carries an Amended line.
- Owner has answered Q1–Q10, or each unanswered one is listed as blocking.
- A cost estimate for Phase 0 from the official AWS Price List under the chosen budget option is saved in `docs/phases/phase-0-cost.md`, and the owner has accepted it.

### M0.2 Monorepo scaffold

Deliverables
- Git repository on GitHub under the owner's organisation; `main` protected (no direct push, required checks, admins included).
- Cargo workspace (`apps/api`, `apps/worker`, `crates/*`), pnpm workspace (`apps/web`, `apps/agent-runner`, `packages/*`), with every directory from brief §3. Empty crates compile; no placeholder logic is merged.
- `rust-toolchain.toml`, `.nvmrc`/`packageManager` pin, exact version pins, committed lockfiles. Versions checked against current official docs and maintenance status at the time of adding.
- rustfmt, Clippy (`-D warnings`), `#![forbid(unsafe_code)]` in every crate; ESLint, Prettier, `tsc --strict`.
- Pre-commit hooks (format, lint, gitleaks).
- `CODEOWNERS` routing tenant separation, sign-in, billing, deploy pipeline, gate, IAM and network paths to the owner.
- Pull request template with the definition-of-done checklist.
- Task runner with `dev`, `test`, `lint` (choice recorded in a decision note).
- `README.md` with one-command local setup; `SECURITY.md`.
- Dependency ban: no AWS SDK crate outside `crates/providers/aws` (cargo-deny or equivalent).

Acceptance
- Fresh clone → one command → `test` and `lint` pass locally.
- A test PR that pushes directly to `main` is refused.

### M0.3 Threat model v0

Deliverables
- `docs/threat-model/README.md`: STRIDE model of the whole platform, starting from plan section 18's threats table.
- `docs/threat-model/controls-map.md`: each threat → control → test (or "test due in Phase N").
- `docs/threat-model/security-requirements-by-phase.md`: every requirement in brief §5 mapped to the phase that delivers it.
- Phase 0 specific threats (below) fully covered.

Acceptance
- Every row of plan section 18's threats table and every bullet of brief §5 appears exactly once in the mapping.

### M0.4 AWS bootstrap: owner's manual steps

> Amended 2026-12-19 ([0029](../decisions/0029-demo-build-one-free-account.md)). The original version (organisation, Identity Center, member accounts) was carried out on 2026-12-18. That organisation was closed on 2026-12-19.

Deliverables
- `docs/runbooks/aws-bootstrap.md`, rewritten for one account. The steps:
  - the owner signs up on the **Free plan** (done 2026-12-19, through "Sign up for AWS (new)" with a Builder ID);
  - the owner turns on MFA for the Builder ID;
  - the owner signs in on the command line with `aws login`, which gives `AccountFullAccessRole` credentials;
  - the owner records the sign-up date (the Free plan ends six months later) and the account id in `private/aws-accounts.md`.
- Each step has a verification command.

Acceptance
- Owner confirms each step done; agent verifies with the listed read-only commands.
- **Stop point:** creating the account is owner-approved and owner-performed. Nobody creates or joins an organisation, sets up Control Tower or upgrades the plan.

### M0.5 AWS foundations in OpenTofu

> Amended 2026-12-19 ([0029](../decisions/0029-demo-build-one-free-account.md)). One account, no organisation. Items the Free plan does not offer are replaced as marked.

Deliverables (`infra/bootstrap`, `infra/modules`, `infra/platform`)
- State backend: S3 (KMS, versioning, TLS-only policy, Block Public Access) with locking; one state per environment.
- KMS customer managed keys per purpose (state and logs; one per environment).
- GitHub OIDC provider and roles: read-only plan, bootstrap apply (protected environment `aws-bootstrap`), one deploy role per environment. Each role's trust is scoped to the repository and a branch or environment. Each role is least privilege and scoped by name prefix and `environment` tag.
- ~~Service control policies~~ → a **permissions boundary** on every CI and deploy role. The boundary denies:
  - IAM users and access keys;
  - regions other than `eu-north-1`, except named global services and the `us-east-1` WAF;
  - stopping CloudTrail or Config;
  - changing the state and log buckets;
  - changing the boundary itself, except for the bootstrap role.
- A `shipsure-readonly` role for day-to-day reading, assumable from the AWS-managed `AccountFullAccessRole`.
- Budget of USD 15 a month (credits excluded), alerting at 50%, 80% and 100% to the owner's alert address (`ALERT_EMAIL`). At 100% a budget action attaches `shipsure-budget-brake` to the deploy roles. AWS Cost Anomaly Detection on.
- Detection:
  - one multi-Region CloudTrail trail with log file validation into a KMS-encrypted, versioned, TLS-only bucket;
  - AWS Config with the managed rules in decision 0029;
  - ~~GuardDuty, Security Hub, Access Analyzer~~ → EventBridge rules on CloudTrail events (root sign-in, console sign-in without MFA, IAM changes outside CI, CloudTrail or Config stopped, security group open to the world, KMS key deletion), sent by SNS to the owner;
  - Access Analyzer policy validation in CI.
- One VPC per environment in `eu-north-1` (both in the same account): private subnets, VPC endpoints only for the AWS services actually used, no NAT gateway unless the owner approves one, no public subnets except for the ALB.
- Account-level S3 Block Public Access, EBS encryption by default, IMDSv2 required; resource tags `environment` and `owner` everywhere.
- Scheduled drift detection and a scheduled credential-report check (no IAM users, no access keys).

Acceptance
- `tofu plan` posted on the PR; apply runs only from the pipeline (except the one first apply from the owner's machine, recorded in the Phase 0 report).
- ~~Security Hub: no unaddressed critical or high finding~~ → every AWS Config rule from decision 0029 is compliant; Checkov and Access Analyzer policy validation pass.
- The IAM credential report shows no IAM users and no access keys.
- Each alert rule is proven once: for example, a root sign-in produces an email.
- The open checks in decision 0029 are answered: Fargate on the Free plan, the WAF in `us-east-1`, and no blocking policy from AWS's organisation.

### M0.6 Spikes (throwaway code, findings kept)

- **Amended 2026-12-20 ([0032](../decisions/0032-phase-0-deferrals.md)):** S2 and S3 run in Phase 0; S1 is deferred until the owner sets a token budget (Q10). M0.5's "each alert rule is proven once" is deferred to Phase 1 beyond the proven error alarm.

Each time-boxed to two days in `spikes/` on a branch that is never merged; findings in `docs/phases/phase-0-spikes.md`.

| Spike | Question | Measures |
| --- | --- | --- |
| S1 | How often does the agent complete a fixed set of tasks, asked in Swedish and English, on the Actix backend with each frontend? | Success rate, tokens/cost, time per task, failure modes |
| S2 | Is AgentCore Runtime available in `eu-north-1`, and how fast does a preview start in it? | Availability (live API), cold and warm start times, install-cache effect, cost per hour |
| S3 | Can the worker apply and destroy a per-app stack? (Demo: in a throwaway VPC in the one account, destroyed after the spike, decision 0029; was wl-dev) | Apply/destroy times, leftover billable resources, credential scoping |

Acceptance
- Findings written; the owner has decided whether any changes the plan (recorded as decision notes).
- S3 leaves no billable resources (verified).

### M0.7 CI

Deliverables (GitHub Actions, every action pinned to a full commit SHA)
- Rust: fmt, Clippy, tests, coverage measurement (thresholds enforced as code arrives), cargo-deny, cargo-audit.
- TypeScript: lint, type check, tests, OSV scan for npm.
- Infra: `tofu fmt`/`validate`, infra-code scanning, plan posted on PR.
- Semgrep, gitleaks on every PR.
- Container images: minimal, non-root, read-only root FS; image scan; SBOM per build; signing; ECR immutable tags.
- OpenAPI breaking-change check (active once `api` exposes a document).
- Automated dependency update PRs.
- Any high or critical finding blocks merge.

Acceptance
- A PR with a deliberately failing check cannot be merged (demonstrated, linked in report).

### M0.8 CD to dev and staging + thin slice

Deliverables
- Build once; promote the same image digest dev → staging. Signature verified in the deploy step.
- Under budget option A: the pipeline creates `staging` from OpenTofu on merge, deploys, runs the checks, and destroys it after a fixed window; a scheduled job destroys anything left running. On the Free plan, merges are coalesced so that at most one staging run waits at a time (decision 0029).
- ECS Fargate services `api`, `worker`, `web`; ALB in private-origin setup behind CloudFront + WAF; RDS PostgreSQL (encrypted, TLS required, PITR, deletion protection); S3; SQS + DLQ; Secrets Manager; Cognito.
- ECS deployment circuit breaker with automatic rollback.
- Thin slice: `api` `/readyz` succeeds only after reaching the database; `web` renders a page from an authenticated API call (Cognito code flow + PKCE, server-side session, HttpOnly cookie); `worker` consumes one SQS message (outbox → SQS path).
- Migration roles separate from the app role; app role cannot bypass RLS.

Acceptance
- A merge to main reaches staging with no manual step.
- A deliberately broken deploy rolls back by itself.
- A restore from an RDS backup has been run once in dev (backups count only after a restore).

### M0.9 Observability baseline

- **Design ([0031](../decisions/0031-observability-baseline.md), accepted 2026-12-20):** OpenTelemetry through an ADOT collector sidecar to X-Ray and CloudWatch OTLP; alarms on ALB, SQS, ECS metrics and `ERROR` log lines; alerts on a persistent `shipsure-ops-alerts` topic; a manual `alarm-drill` workflow for the acceptance test.

Deliverables
- OpenTelemetry traces and metrics, JSON logs with request ids, exported to CloudWatch, for `api`, `worker`, `web`.
- Rate, error and latency metrics; alarms, each linked to a runbook in `docs/runbooks/`; one dashboard.
- Alerts reach the owner (Q7).

Acceptance
- A forced error fires an alarm that reaches the owner's address; its runbook link resolves.

### M0.10 Phase report

`docs/phases/phase-0-report.md` from the template, with every gate statement, the command that verified it and its result, skipped items, known risks, and owner tasks as done/open. Then **stop and wait for "Phase 0 approved"**.

---

## Threats this phase adds

| Threat | Control | Test |
| --- | --- | --- |
| CI supply chain: compromised third-party action | Actions pinned to SHAs; minimal workflow permissions | Lint check that every `uses:` is a SHA |
| OIDC role assumable from another repo or branch | Trust policy conditions on repo + ref/environment | Negative test: assume from a fork/other branch fails |
| Over-privileged deploy roles | Least privilege scoped to named resources; Access Analyzer | Access Analyzer findings = 0 unreviewed |
| Long-lived keys created | ~~SCP~~ permissions boundary denies IAM users and access keys; people sign in with a Builder ID with MFA (decision 0029) | Credential report check in CI (scheduled) |
| State file exposure | Encrypted S3, TLS-only, restricted bucket policy | Policy test: unauthenticated / non-TLS access denied |
| Console drift | Drift detection schedule; ~~SCPs~~ day-to-day sign-in is read-only; IAM-change alerts (decision 0029) | Scheduled drift job alerts on change |
| Secret in repo or CI logs | gitleaks pre-commit + CI; masked outputs | Seeded-secret PR is blocked |
| Origin reached around CloudFront/WAF | ALB accepts only CloudFront (managed prefix list + secret header) | Direct ALB request refused |
| Public RDS or S3 | Private subnets; account-level Block Public Access | Config rules + test request |
| Session/token leakage on the thin slice | Server-side sessions, HttpOnly/Secure/SameSite cookie, CSP | Playwright check: no token in JS-readable storage |
| Cost runaway | Budgets with alerts; owner approval past dev budget | Budget alert test notification |

## How the gate will be proven

| Gate statement | Proof |
| --- | --- |
| PR runs every check; failure blocks merge | Demo PR with a failing test; screenshot/API output of blocked merge; branch protection settings via `gh api` |
| Merge to main reaches staging with no manual step | Workflow run link from merge to staging deploy; `/readyz` 200 on staging |
| Broken deploy rolls back by itself | Deploy an image whose `/readyz` fails; ECS events show circuit-breaker rollback; previous task definition serving |
| No long-lived cloud key; ~~Security Hub clean~~ security checks clean (decision 0029) | Credential report: no IAM users, no access keys; permissions boundaries in place; every AWS Config rule from decision 0029 compliant; Checkov and Access Analyzer policy validation pass in CI |
| Spike findings written; owner decided | `docs/phases/phase-0-spikes.md` + decision notes |
| Decisions recorded; owner tasks listed | `docs/decisions/README.md`; owner-task table in report |

## Stop-and-ask points in this phase

Creating any AWS account · creating or joining an AWS organisation, Control Tower, or upgrading the Free plan (ends the credits, decision 0029) · spending beyond the dev budget · requesting any quota · changing DNS · anything touching production credentials · deleting resources (including spike teardown) · buying anything.
