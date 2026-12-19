# 0013. Development budget of about USD 60 per month

- Status: Accepted: option A (owner, 2026-12-18); amended by [0029](0029-demo-build-one-free-account.md): USD 15 per month on Free plan credits while the account is on the Free plan
- Date: 2026-12-18
- Deciders: owner
- Plan sections affected: `19-build-roadmap.md` (Phase 0), `docs/phases/phase-0-plan.md`

## Context

The owner set the monthly development budget at about USD 60. The brief's Phase 0 asks for dev **and** staging control-plane environments, each running the full stack: ECS Fargate (`api`, `worker`, `web`), an ALB, CloudFront with WAF, RDS PostgreSQL, S3, SQS, Secrets Manager, Cognito, VPC endpoints, plus org-wide CloudTrail, GuardDuty, Security Hub, Config and Access Analyzer.

Rough order of magnitude (**from memory, not verified: the brief forbids relying on remembered prices, so M0.1 produced a real estimate from the AWS Price List: see `docs/phases/phase-0-cost.md`, which confirms about USD 131 per month for one always-on environment**): an ALB, a small RDS instance, a few small Fargate tasks, a WAF web ACL, several interface VPC endpoints and NAT (if used) are each in the range of several to tens of USD per month per environment. Two always-on environments plausibly land in the **low hundreds of USD per month**, before model tokens for spikes and the eval suite.

So the brief's Phase 0, run always-on, very likely does not fit USD 60.

## Options

**A. Ephemeral environments, keep USD 60 (recommended).**
- Always on: only the cheap foundations (org security services, state bucket, KMS keys, Route 53 zone, budgets, Cognito, ECR, Secrets Manager).
- `staging` is created by the pipeline on merge, runs the E2E and rollback tests, and is destroyed after a fixed window (for example 2 hours) or at night. `dev` exists only while someone is working.
- Single-AZ RDS outside production; no NAT gateway (VPC endpoints only for services actually used); smallest sizes; Fargate Spot where safe.
- The Phase 0 gate still holds: "a merge to main reaches staging with no manual step" is proven by the pipeline creating staging and deploying to it.
- Cost of this option: more pipeline work (create/destroy must be reliable), and staging is not continuously monitored. That is acceptable before customers exist.
- Model tokens for spikes and evals are **not** covered by USD 60; they need their own small cap (owner sets it).

**B. Raise the budget during Phase 0 build-out** to what the calculator estimate says, then cut back. Simpler, faster, costs more.

**C. Cut scope.** Defer staging until Phase 2 and run only dev. This breaks the brief's Phase 0 gate and needs the owner to amend the brief.

## Decision

**Option A: ephemeral environments within about USD 60 a month.** Before anything is created, M0.1 produces an estimate from the official AWS Price List (`docs/phases/phase-0-cost.md`) for the owner to accept. The token budget for spikes and the eval suite is set separately by the owner (Q10). Budget alerts at 50%, 80% and 100% of the chosen amount go to the owner's alert address (`ALERT_EMAIL`), and AWS Cost Anomaly Detection is enabled.
