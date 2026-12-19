# 0025. Thin slice on cheap temporary environments (M0.8)

- Status: Accepted (owner, 2026-12-18). The domain is **deferred**: code is built now; the full thin slice deploys once a domain exists; account wiring amended by [0029](0029-demo-build-one-free-account.md)
- Date: 2026-12-18
- Deciders: owner
- Implements: brief §7 Phase 0 step 8; decisions 0013 (budget), 0023 (foundations)

## Context

M0.8 proves CD to dev and staging with a thin slice on the real stack: the API answers `/readyz` after reaching the database, the web app renders a page from an authenticated API call, and the worker handles one SQS message, on ECS, ALB, CloudFront with WAF, RDS, S3, SQS, Secrets Manager and Cognito. The owner asked to keep development cheap. Prices below are from AWS's price lists and pricing API for eu-north-1, read 2026-12-18.

## Decision

### Two layers per environment

| Layer | Holds | Lives | Cost |
| --- | --- | --- | --- |
| `base` | Cognito user pool and app client, SQS queue + DLQ, S3 bucket, ECR repositories (cp-dev only; staging pulls by digest), one KMS key, Route 53 zone for the environment's subdomain | Always | About USD 1–2 per environment per month (KMS key 1.00, zone 0.50, storage cents; Cognito, SQS within free allowances) |
| `runtime` | Internal ALB, CloudFront distribution with a **VPC origin**, WAF web ACL, RDS PostgreSQL, ECS cluster and three Fargate services, interface VPC endpoints, one NAT gateway, ACM certificates | Only while needed | About **USD 0.21 per hour** |

### Runtime per hour (eu-north-1)

| Part | Choice | USD/h |
| --- | --- | --- |
| Load balancer | **Internal** ALB in private subnets, reached by CloudFront through a VPC origin (no extra charge; no public subnets or public IPv4 for the ALB) | 0.0315 |
| VPC endpoints | 6 interface endpoints in one AZ: ECR api, ECR dkr, CloudWatch Logs, Secrets Manager, SQS, Cognito IdP. S3 gateway endpoint free | 0.063 |
| Egress | One NAT gateway (+ its IPv4), only because the web server must reach Cognito's OAuth token endpoint, which has no PrivateLink endpoint | 0.051 |
| Database | RDS PostgreSQL db.t4g.micro, single-AZ, 20 GB gp3, encrypted, TLS required | 0.019 |
| Compute | `api`, `worker`, `web`: 0.25 vCPU / 0.5 GB each, ARM | 0.033 |
| WAF | Web ACL + 4 rules, prorated hourly | 0.012 |
| **Total** | | **≈ 0.21** |

### When environments run

- **staging:** created by the pipeline after a merge to main, deployed, tested (`/readyz`, authenticated page, SQS message, deliberate broken deploy rolls back), then destroyed. About 1 hour per run.
- **dev:** created on request (`workflow_dispatch` "dev up"), never automatically.
- **Reaper:** an hourly scheduled workflow destroys any runtime older than its `expires-at` tag (default 2 hours). It reports what it destroyed.
- Expected: staging ~45 h and dev ~20–40 h a month → **USD 14–18** runtime, plus ~USD 3 base. With the foundations (USD 19–31) the total stays within USD 60.

### Domain and TLS

- The brief requires TLS on every hop, including CloudFront → ALB, so the ALB needs a certificate for a real name. `shipsure.se` was available in Route 53 on 2026-12-18 (USD 32 per year; not covered by AWS credits). **The owner chose to wait on buying it** (2026-12-18). Until then, M0.8 builds and tests everything that does not need the domain; the runtime layer is applied only after the domain exists. Trademark check first (decision 0015).
- The management account's zone delegates `dev.shipsure.se` and `staging.shipsure.se` to zones in cp-dev and cp-staging, so each environment manages only its own records.

### What stays as the brief says

Private subnets for all services; VPC endpoints for AWS services; RDS encrypted with TLS required; KMS everywhere; WAF in front; Cognito code flow with PKCE and server-side sessions; images built once and promoted by digest; ECS circuit breaker with rollback; production-grade settings (Multi-AZ, deletion protection, backups) are for production and are **off in dev and staging** to save cost.

## Alternatives considered

| Alternative | Saves | Why not |
| --- | --- | --- |
| NAT gateway only, no interface endpoints | ~USD 0.06/h | Brief §5 requires VPC endpoints for AWS services |
| NAT instance (EC2) instead of NAT gateway | ~USD 0.04/h | An EC2 instance to patch and secure; a NAT gateway is managed ("rent before you build") |
| Public ALB with secret header instead of VPC origin | nothing | Costs more (public IPv4) and exposes the ALB |
| HTTP between CloudFront and an internal ALB | domain cost | Breaks "TLS on every hop" |
| Always-on staging | — | About USD 150/month |
| Aurora Serverless v2 scale-to-zero | storage only when idle | Not "RDS for PostgreSQL" as fixed by the brief; resume latency |
