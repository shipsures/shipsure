# Security requirements by phase

Version v0 (M0.3, 2026-12-18). Every requirement in `docs/BRIEF.md` §5, split into checkable items, with the phase (and Phase 0 milestone) that delivers it and the threats it controls ([`controls-map.md`](controls-map.md)). Each requirement appears once. "Ongoing" means it starts in the named phase and applies to every later change.

Phase gates check this table: a phase is not done while a row assigned to it is open (`AGENTS.md` §9).

## Standards

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| S1 | Build to OWASP ASVS Level 2 | Ongoing from 0 | all |
| S2 | ASVS Level 3 for sign-in, tenant separation, the gate, sign-off and the deploy pipeline | 0 (sign-in, pipeline), 1 (tenancy), 3 (gate, sign-off) | TM-008, 009, 010, 016, 017, 022 |
| S3 | Check against OWASP Top 10 and OWASP API Security Top 10 | Each phase report from 1; DAST from 4 | TM-009, 012, 013 |
| S4 | Check against the CIS AWS Foundations Benchmark | 0 (M0.5, via Security Hub; demo 0029: Checkov CIS checks and AWS Config rules) | TM-032, 034, 039 |
| S5 | Design so a later SOC 2 audit is possible | Ongoing from 0 | TM-019 |
| S6 | Never claim a certification the platform does not hold | Ongoing (in `SECURITY.md` since M0.2) | — |

## Threat model

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| TMR1 | STRIDE threat model in `docs/threat-model/`, starting from the plan's threats table | 0 (M0.3, this document) | all |
| TMR2 | Updated at the start of every phase, before code | Every phase | all |
| TMR3 | Each threat mapped to a control and a test | 0 (M0.3), maintained | all |

## Accounts and access

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| AA1 | Separate accounts for management, log archive, security, control plane (dev, staging, prod) and workloads (dev, prod) under AWS Organizations | 0 (M0.4 owner, M0.5); cp-prod at start of 4; wl-prod in 2. **Demo (0029): one account until before Phase 2** | TM-001, 029 |
| AA2 | Service control policies | 0 (M0.5); demo (0029): permissions boundaries until the organisation returns | TM-032, 044 |
| AA3 | People sign in through IAM Identity Center with MFA | 0 (M0.4); demo (0029): Builder ID with MFA to the AWS-managed role, `aws login` | TM-032 |
| AA4 | No IAM users and no long-lived access keys anywhere | 0 (M0.5) | TM-032 |
| AA5 | CI assumes roles through OIDC | 0 (M0.5, M0.7) | TM-031 |
| AA6 | Every role least privilege, scoped to named resources | Ongoing from 0 | TM-034, 023 |

## Detection

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| D1 | Organisation-wide CloudTrail into the log archive account | 0 (M0.5); demo (0029): account trail | TM-019 |
| D2 | GuardDuty, Security Hub, AWS Config, IAM Access Analyzer | 0 (M0.5); demo (0029): AWS Config (daily, lasting and security-relevant types only: 0042, 0049), CloudTrail alerts, Access Analyzer policy validation in CI (the others are not on the Free plan) | TM-034, 039, 024 |
| D3 | Alerts routed to the owner | 0 (M0.5, M0.9) | all |

## Network

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| N1 | Databases and services in private subnets | 0 (M0.5, M0.8) | TM-039 |
| N2 | Only CloudFront and the load balancer reachable from the internet | 0 (M0.8) | TM-038 |
| N3 | Security groups allow named flows only | 0 (M0.8), 2 (per app) | TM-001 |
| N4 | VPC endpoints for AWS services | 0 (M0.5, M0.8) | TM-039 |
| N5 | Sandbox egress through an allow-list | 1 | TM-005, 002 |
| N6 | Customer apps follow the plan's isolation rules | 2 | TM-001 |

## Data

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| DA1 | TLS 1.2 or later on every hop | 0 (M0.8) | TM-010 |
| DA2 | KMS encryption at rest for RDS, S3, SQS, logs and infrastructure state | 0 (M0.5, M0.8) | TM-033, 039 |
| DA3 | S3 Block Public Access at account level | 0 (M0.5) | TM-039 |
| DA4 | Bucket policies refuse requests without TLS | 0 (M0.5) | TM-033, 039 |
| DA5 | Backups count only after a restore from them has been run | 0 (M0.8 dev restore), 7 (drill) | TM-026 |

## Tenancy

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| TE1 | Row-level security on every workspace-scoped table | 1 | TM-008 |
| TE2 | Each request runs in a transaction that sets the workspace as a transaction-local setting the policies read | 1 | TM-008 |
| TE3 | The application role owns no tables and cannot bypass RLS | 0 (M0.8 roles), 1 | TM-008 |
| TE4 | The application role has only INSERT and SELECT on audit, gate-decision and sign-off tables | 1 (audit), 3 (gate, sign-off) | TM-018, 017 |
| TE5 | Migrations run under a separate role | 0 (M0.8) | TM-008, 026 |
| TE6 | Every endpoint has a cross-tenant negative test | Ongoing from 1 | TM-008, 009 |

## Authentication and authorisation

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| AU1 | MFA mandatory for platform admins and reviewers | 1 (admins), 3 (reviewers) | TM-004, 040 |
| AU2 | Tokens never reach browser JavaScript; the browser holds only a Secure, HttpOnly, SameSite cookie | 0 (M0.8) | TM-010 |
| AU3 | The API validates signature, issuer, audience, expiry and token use on every request | 0 (M0.8) | TM-010 |
| AU4 | Authorisation is deny by default | 0 (M0.8) | TM-009 |
| AU5 | A route cannot be registered without declaring its required permission | 0 (M0.8) | TM-009 |

## Application

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| AP1 | Validate all input at the boundary, with size limits | 0 (M0.8), ongoing | TM-012, 013 |
| AP2 | Parameterised queries only | 0 (M0.8), ongoing | TM-012 |
| AP3 | Content Security Policy, HSTS and the other standard security headers | 0 (M0.8) | TM-010, 011, 012 |
| AP4 | CSRF protection on cookie-authenticated routes | 0 (M0.8) | TM-012 |
| AP5 | Rate limits on every public endpoint | 0 (M0.8 edge), 1 (per endpoint) | TM-013 |
| AP6 | Verified signatures and replay protection on every webhook | 1 (GitHub), 2 (AWS events), 4 (Stripe) | TM-014 |
| AP7 | SSRF protection wherever the platform fetches a URL, above all in the preview proxy | 1 | TM-007 |
| AP8 | Errors never leak internals | 0 (M0.8) | TM-012 |
| AP9 | `#![forbid(unsafe_code)]` in every crate | 0 (M0.2, in place) | — |
| AP10 | No `unwrap`, `expect` or panic on a request path | 0 (M0.2 lints in place; enforced as code arrives) | TM-013 |

## Secrets

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| SE1 | Secrets only in Secrets Manager | 0 (M0.5, M0.8) | TM-006, 036 |
| SE2 | Never in the repository, logs, prompts, model calls, CI output or a committed environment file | Ongoing from 0 (gitleaks M0.2, CI M0.7, redaction 1) | TM-006, 036 |
| SE3 | Customer secrets follow plan section 15: the deploy role can write a customer secret and cannot read it | 2 | TM-023 |

## Supply chain

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| SC1 | Commit lockfiles | 0 (M0.2, in place) | TM-003 |
| SC2 | Advisory, licence and dependency checks on every pull request (cargo-deny, cargo-audit, OSV for npm) | 0 (M0.2 local, M0.7 CI) | TM-003 |
| SC3 | Automated dependency update pull requests | 0 (M0.7) | TM-003 |
| SC4 | GitHub Actions pinned to full commit SHAs | 0 (M0.7) | TM-030 |
| SC5 | Minimal, non-root container images with a read-only root filesystem | 0 (M0.7) | TM-021 |
| SC6 | Scan every image, SBOM per build, sign images, verify the signature at deploy | 0 (M0.7, M0.8) | TM-021 |
| SC7 | ECR tags immutable | 0 (M0.5) | TM-021 |

## The agent

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| AG1 | Everything the coding agent reads is untrusted input | 1 | TM-002 |
| AG2 | The agent receives no cloud credentials and no production access | 1 | TM-002, 005 |
| AG3 | Customer code never runs in the control plane | 1 | TM-001, 005 |

## Audit

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| AD1 | Record who asked, what changed, what the gate decided, who signed off and what deployed, in append-only tables | 1 (requests), 2 (deploys), 3 (gate, sign-off) | TM-018, 019 |
| AD2 | Logs are structured and hold no secrets and no personal data beyond ids | 0 (M0.9), ongoing | TM-006 |

## Verification

| # | Requirement | Phase | Threats |
| --- | --- | --- | --- |
| V1 | Static analysis, secret scanning, dependency audit, image scanning and infrastructure-code scanning in CI | 0 (M0.7) | TM-003, 021, 036 |
| V2 | A high or critical finding blocks the merge | 0 (M0.7) | TM-003, 021 |
| V3 | Dynamic scan against staging | 4 | TM-012 |
| V4 | Outside review of tenant separation, sign-in, billing, the gate and the pipeline before public launch | 7 (engaged by the owner) | TM-008, 010, 016, 017, 022 |

## Totals

69 requirements. Phase in which each is first delivered (a requirement delivered across several phases counts at its first; TMR2 "every phase" counts at 0):

| Phase | Requirements |
| --- | --- |
| 0 | 52 |
| 1 | 13 |
| 2 | 2 |
| 4 | 1 |
| 7 | 1 |
