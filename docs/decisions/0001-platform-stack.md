# 0001. Platform stack fixed by the brief

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (`docs/BRIEF.md` §2)
- Plan sections affected: `docs/plan/04-technology-choices.md`

## Context

The plan was written before the stack was fixed and left several rows Recommended or Open. The brief fixes the stack and states that where the brief and plan disagree, the brief wins.

## Decision

Fixed by the owner: AWS; Rust with Actix Web for every backend service; Next.js for the web app; PostgreSQL on RDS; S3.

Defaults (changeable only through a new decision note the owner approves):

| Area | Choice |
| --- | --- |
| Backend runtime | Stable Rust pinned in `rust-toolchain.toml`, Tokio, one Cargo workspace |
| Data access | SQLx, compile-time-checked queries, versioned migrations |
| API contract | OpenAPI generated from code (utoipa), generated TypeScript client, RFC 9457 problem details, routes under `/v1` |
| Web | Next.js App Router, strict TypeScript, Tailwind CSS + shadcn/ui, TanStack Query, Zod, pnpm workspace |
| Compute | ECS on Fargate for `api`, `worker`, `web` (Next.js standalone), private subnets behind an ALB |
| Edge | CloudFront + AWS WAF, Route 53, ACM |
| Database | RDS PostgreSQL: Multi-AZ in prod, encrypted, TLS required, PITR, deletion protection |
| Object storage | S3: Block Public Access, KMS, versioning, lifecycle rules |
| Jobs | SQS with DLQs fed by a transactional outbox; EventBridge Scheduler ([0004](0004-jobs-on-sqs-with-outbox.md)) |
| Sign-in | Cognito, OIDC code flow with PKCE, server-side sessions in the web app ([0006](0006-platform-sign-in-cognito.md)) |
| Secrets and keys | Secrets Manager, KMS customer managed keys |
| Infrastructure code | OpenTofu; state in S3 with locking + encryption; one state per environment and per customer app ([0003](0003-infrastructure-code-opentofu.md)) |
| CI/CD | GitHub Actions; AWS access only via OIDC roles |
| Telemetry | OpenTelemetry traces, metrics, JSON logs → CloudWatch |
| Build sandboxes | Bedrock AgentCore Runtime behind the provider interface |
| Coding agent | Claude Agent SDK in a small TypeScript runner (`apps/agent-runner`) that runs only inside sandboxes and reaches models through the platform proxy |
| Payments | Stripe Billing |
| Platform email | Amazon SES |
| Gate scanners | Semgrep, gitleaks, OSV-based dependency audit |

## Consequences

- Every version is checked against current official docs when added, pinned exactly, and its lockfile committed. Maintenance status is checked before adoption.
- The plan's technology section is corrected to match this note.

## Alternatives considered

The plan's own recommendations; superseded by the brief. Individual differences have their own notes (0002–0007).
