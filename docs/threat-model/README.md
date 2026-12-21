# Threat model

- Version: **v1** (start of Phase 1, 2026-12-21; v0 was M0.3, 2026-12-18)
- Method: STRIDE per trust boundary, starting from the threats table in `docs/plan/18-security-audit-and-operations.md`
- Owner review: required (`CODEOWNERS`)

This is the threat model for the whole platform as planned, not only what exists today. Each threat has a stable id (`TM-NNN`), a control and a test, and names the phase that delivers them. The full mapping is in [`controls-map.md`](controls-map.md). Every requirement in `docs/BRIEF.md` §5 is mapped to its delivering phase in [`security-requirements-by-phase.md`](security-requirements-by-phase.md).

## How this document is maintained

- **Updated at the start of every phase, before any code** (`docs/BRIEF.md` §5). The phase plan lists the threats the phase adds, by id.
- A pull request that adds an exposure (a new endpoint, trust boundary, data store, external call or permission) adds or updates a threat in the same pull request (`AGENTS.md` §11).
- Ids are never reused or renumbered. A threat that no longer applies is marked **Retired** with the reason.
- A control counts as **in place** only when its test exists and passes in CI or a recorded demo script. Until then the status is **Planned (Phase N)**.
- The source code, infrastructure layout and gate rules are public ([decision 0016](../decisions/0016-public-repository.md)). This model assumes attackers know all of them. No control relies on secrecy of design.

## Scope

In scope: the control plane (web, API, worker, database, queues), build sandboxes and the agent, the model proxy, the safety gate and reviewer portal, the deploy pipeline and provider layer, customer app hosting on AWS, the GitHub integration, billing and messaging, the platform's own CI/CD and AWS organisation, and the developer machine that holds the agent's GitHub App key.

Out of scope until their phase is planned: Azure (Phase 6), customer-owned cloud accounts (Phase 7), native mobile apps (out of scope for launch).

## Assets

| Id | Asset | Why it matters |
| --- | --- | --- |
| A1 | Customer app data (each app's database and storage) | Personal data of customers' own users; GDPR |
| A2 | Control-plane data (workspaces, users, projects, chats, change requests) | Cross-tenant exposure ends trust |
| A3 | Customer secrets (API keys for their apps) | Lets an attacker act as the customer at third parties |
| A4 | Platform secrets (GitHub App key, Stripe key, model API key, signing keys) | Lets an attacker act as the platform |
| A5 | Integrity of sign-offs and gate decisions | The product's core promise |
| A6 | The audit log | Evidence for customers, insurers and the warranty |
| A7 | The deploy pipeline and production releases | One road to production |
| A8 | AWS organisation, accounts and IAM | Root of every other control |
| A9 | Source code and build artefacts (platform repo, images) | Supply chain |
| A10 | Sender reputation (email, SMS) | One abuser harms every customer's deliverability |
| A11 | Money: cloud spend, model tokens, Stripe balance | Cost abuse can end a small business |

## Actors

| Id | Actor | Trust |
| --- | --- | --- |
| P1 | Anonymous internet user | None |
| P2 | Customer user (owner, editor, viewer) | Authenticated, limited to their workspace |
| P3 | A customer's own end users | Untrusted, reach only the customer's app |
| P4 | Reviewer | Authenticated with MFA; read-only on assigned changes |
| P5 | Platform admin (the owner today) | Highest trust; every action audited |
| P6 | The coding agent | **Untrusted output**: reads attacker-controllable content |
| P7 | A malicious customer | Authenticated, actively hostile; controls their app's code |
| P8 | Third-party services (GitHub, Stripe, model providers through Amazon Bedrock, AWS) | Trusted for their function; webhooks verified |
| P9 | Supply-chain attacker | Controls a dependency, action or image |

## Trust boundaries

```text
            P1/P2/P4/P5 browsers                         P3 end users
                   │ B1                                       │ B7
           CloudFront + WAF                         CloudFront/WAF (per app)
                   │                                          │
   ┌───────────── ALB ── control plane (cp-* accounts) ──┐   ALB ── customer app tasks
   │  web (Next.js) ──B2── api (Actix) ──B3── RDS/S3/SQS │   (wl-* accounts, one task
   │                          │       worker ─────────┼B6─▶ role + SG per app)
   │                          │B4                     │
   │          GitHub App ◀────┘  ◀── webhooks (B5: GitHub, Stripe, AWS)
   └────────────────────────────┬────────────────────────┘
                                │ B8 (short-lived, repo-scoped token)
                    build sandbox (AgentCore microVM, wl-dev/wl-prod)
                     agent-runner ──B9── model proxy ── Amazon Bedrock (0033)
                     preview ◀──B10── preview proxy (authenticated)
   CI/CD: GitHub Actions ──B11 (OIDC)── AWS deploy roles
   Owner's machine: agent GitHub App key ──B12── GitHub
   build sandbox ──B13── egress proxy (allow-list) ── package registries, GitHub, model proxy
```

| Id | Boundary | Crossed by |
| --- | --- | --- |
| B1 | Internet → platform edge | Every browser request to the platform |
| B2 | Web server → API | Server-side calls with the user's session |
| B3 | API/worker → data stores | SQL under RLS, S3, SQS, Secrets Manager |
| B4 | Control plane → GitHub | GitHub App installation tokens |
| B5 | Third parties → webhooks | GitHub, Stripe, AWS events |
| B6 | Worker → workload accounts | Assumed deploy roles; OpenTofu applies |
| B7 | Internet → customer apps | Customer end users |
| B8 | Control plane → build sandbox | Session start, repo-scoped token, commands |
| B9 | Sandbox → model proxy → model provider | Prompts, code, tool output |
| B10 | Browser → preview proxy → sandbox | Live preview traffic |
| B11 | CI/CD → AWS | GitHub OIDC → IAM roles |
| B12 | Owner's machine → GitHub | Agent App key in the macOS Keychain |
| B13 | Build sandbox → egress proxy → internet | Package installs, `git` to the app's repository, model calls (added in v1) |

## STRIDE summary

Full rows with controls and tests: [`controls-map.md`](controls-map.md).

| STRIDE | Main threats (ids) |
| --- | --- |
| **Spoofing** | Session or token theft (TM-010), forged webhooks (TM-014), reviewer takeover (TM-004), OIDC role assumed from another repo or fork (TM-031), subdomain takeover and email spoofing (TM-027), stolen agent App key (TM-037) |
| **Tampering** | Gate bypass (TM-016), sign-off replay onto another commit (TM-017), audit tampering (TM-018), poisoned dependency or action (TM-003, TM-030), plan/apply mismatch (TM-022), image tampering (TM-021), state file tampering (TM-033), agent edits protected paths (TM-002) |
| **Repudiation** | A reviewer or admin denies an action (TM-019), customer disputes a deploy (TM-019) |
| **Information disclosure** | Cross-tenant data (TM-008), secrets in prompts or logs (TM-006), preview SSRF (TM-007), deploy role reads customer secrets (TM-023), app reaches another app's data (TM-001), errors leaking internals (TM-012), public repo leaks personal data or account ids (TM-036) |
| **Denial of service** | API flooding (TM-013), runaway agent or token cost (TM-025), compute abuse (TM-024), broken release (TM-020), migration data loss (TM-026), cost runaway in platform accounts (TM-035), spam harming sender reputation (TM-028) |
| **Elevation of privilege** | Sandbox escape (TM-005), app escapes its task role or network (TM-001), missing authorisation on a route (TM-009), control-plane breach pivoting into customer accounts (TM-029), long-lived keys (TM-032), over-privileged roles (TM-034), prompt injection driving the agent (TM-002), admin abuse (TM-040) |

## Highest-priority threats

The brief names a bypass of tenant isolation or of human sign-off as the worst possible defect. These threats carry ASVS **Level 3** controls and the 90% coverage threshold:

- TM-001 app-to-app or app-to-platform reach
- TM-008 cross-tenant control-plane data
- TM-009 missing authorisation on a route
- TM-016 gate bypass
- TM-017 sign-off replay or forgery
- TM-018 audit tampering
- TM-022 plan/apply mismatch in the pipeline

## Open questions for later phases

- Model provider data processing: retention, training and processing location (decision 0012; owner signs before the beta).
- AgentCore Runtime in `eu-north-1`: available, one instance per session (spike S2, 2026-12-20). Egress control needs `VPC` mode, and whether AgentCore can be used on the Free plan is checked in M1.0 (decision 0033).
- The preview origin shares no cookie scope with the builder (TM-011, Phase 1 plan M1.6). Until the domain is bought, previews of different sessions share one origin; accepted for testers only (decision 0033).
