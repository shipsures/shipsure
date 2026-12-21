# Phase 0 report

- Phase: 0 — Foundations
- Dates: 2026-12-18 → 2026-12-21 (report drafted 2026-12-20; approved by the owner 2026-12-21)
- Phase plan: `docs/phases/phase-0-plan.md` (approved 2026-12-18; amended by decisions 0029, 0030, 0031)

> The owner approved Phase 0 on 2026-12-21 (see "Owner approval"). At that time one item was still open: **root MFA** (`mise run verify-aws` on 2026-12-21: `FAIL Root: MFA on, no access keys (root has no MFA)`). It stays an open owner item. Everything else is proven, or deferred with the owner's approval (decision 0032).

## What was built

| Milestone | Status | Pull requests |
| --- | --- | --- |
| M0.1 Decisions and documentation | Done | #1, #2, #20 |
| M0.2 Monorepo scaffold | Done | #3 |
| M0.3 Threat model v0 | Done; kept current (TM-045, TM-046 added in M0.9) | #4 |
| M0.4 AWS bootstrap (owner) | Done twice: an organisation (2026-12-18, closed 2026-12-19), then one Free plan account (decision 0029) | #5, #32 |
| M0.5 AWS foundations | Done in the one account; two acceptance items open (below) | #6–#9, #33, #48 |
| M0.6 Spikes S1–S3 | **S2 and S3 done** (findings in [phase-0-spikes.md](phase-0-spikes.md)); S1 **deferred** by the owner ([0032](../decisions/0032-phase-0-deferrals.md)) | branches `spike/s2-agentcore`, `spike/s3-worker-stack` (never merged) |
| M0.7 CI | Done | #10, #12, #15, #17, #24, #40, #47, #49 |
| M0.8 CD and thin slice | Done | #13, #14, #16, #18, #19, #21, #23, #25–#31, #34, #35, #37–#39 |
| M0.9 Observability baseline | Done | #41–#46 |
| M0.10 Phase report | This document | — |

Highlights:

- **One road to running environments.** Every merge that changes what runs starts a staging run with no manual step. Merges are coalesced, at most one run and one waiting. The run:
  - builds once and signs by digest (cosign);
  - verifies the signatures;
  - applies, migrates, smoke-tests, checks the queue round trip;
  - signs in with Playwright;
  - deploys a broken revision to prove the automatic rollback;
  - destroys the environment (decisions 0025, 0028).
- **Thin slice:**
  - `api` validates Cognito tokens and keeps server-side sessions (`__Host-` cookie, no tokens in the browser);
  - `worker` relays the outbox to SQS and consumes exactly once;
  - `web` renders from an authenticated API call;
  - PostgreSQL on RDS with TLS verified, migrations under a separate role, and an application role that cannot bypass RLS.
- **One Free plan account** (decision 0029), limited by AWS to `eu-north-1` (decision 0030):
  - permissions boundaries instead of SCPs;
  - a trail with alarms, 9 Config rules, a USD 15 budget with a brake;
  - Access Analyzer **policy validation** on every plan;
  - a daily credential-report check.
- **Observability** (decision 0031):
  - OpenTelemetry traces and metrics from `api`, `worker` and `web` through a collector sidecar that we build, scan and sign ourselves (AWS's image had 14 high findings);
  - X-Ray Transaction Search;
  - 13 alarms per environment, each with a runbook link, emailing the owner;
  - a dashboard per environment.

## Gate statements

Source: `docs/plan/19-build-roadmap.md` Phase 0 gate, as amended by decision 0029, and the proof table in the phase plan.

| Statement | How verified | Result | Evidence |
| --- | --- | --- | --- |
| A pull request runs every check, and a failure blocks the merge | Deliberately broken docs link in #11; `protect-main` requires every `ci` job, no bypass | **Proven** | #11 closed unmerged ("the base branch policy prohibits the merge"), 2026-12-18. The ruleset is unchanged since |
| A merge to main reaches staging with no manual step | `deploy.yml` on `push` to `main` (#37) | **Proven** | Run 50547513138 (event `push`, from #37's merge): images, deploy, destroy all succeeded |
| A broken deploy rolls back by itself | `scripts/runtime-rollback-drill.sh` in every deploy run | **Proven** | Run 50539319460: "deploying a broken api revision", "circuit breaker rolled back", "api stable on the previous revision", smoke test passed afterwards |
| No long-lived cloud key exists anywhere | `scripts/check-credential-report.py` (daily in `drift`) | **Proven** | 2026-12-20: 1 row (root), 0 findings; no IAM users (`verify-aws`) |
| Security checks clean (decision 0029 in place of Security Hub) | `mise run verify-aws`; Checkov `iac` job; `scripts/validate-iam-policies.py` | **Not yet: root MFA** | Checkov: pass on main. Access Analyzer: 0 blocking findings across bootstrap (27 policies), base (4 each), runtime (8), after fixing the 4 it found (#48). Config rules: all compliant except `shipsure-root-mfa` (not yet evaluated; root has no MFA); `verify-aws`: 14 pass, 1 fail (root has no MFA), 1 wait (that rule) |
| Spike findings written; owner decided | `docs/phases/phase-0-spikes.md` | **Done** (S1 deferred by the owner, 0032) | S2: AgentCore available in eu-north-1, about 1.4 s to a fresh isolated session instance, USD 0.22–0.32/h per busy preview. S3: the worker applies a per-app stack in 61–82 s and destroys it in about 160 s as a per-app tagged session; cross-app and shared-resource changes refused; nothing billable left |
| Decisions recorded; owner tasks listed | `docs/decisions/README.md` (0001–0031); the table below | **Done** | — |

## Milestone acceptance not yet met

| Item | Milestone | What is missing | Who |
| --- | --- | --- | --- |
| Root MFA on | M0.5, gate | AWS reports `AccountMFAEnabled: 0`; Config rule `shipsure-root-mfa` not yet compliant | Owner |
| "Each alert rule is proven once" | M0.5 | Proven: the worker error alarm (alarm drill run 50654398322, owner received the email). The remaining rules are **deferred to Phase 1** by the owner ([0032](../decisions/0032-phase-0-deferrals.md)) | — |

## Definition of done

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 1 | Checklist fully implemented, no stubs/TODOs/disabled tests | **Almost** | Open: root MFA. Deferred with approval: S1 and the alert-rule proofs (0032). No stubs or disabled tests are merged |
| 2 | CI green on main, including coverage and scans | Yes | Coverage enforced since #49. Rust 85.5% overall, 93.8% critical (about 92.4% without the unit-test lines inside `auth.rs`). Web 98.7%. Scans: cargo-deny, cargo-audit, OSV, gitleaks, Semgrep, Checkov, zizmor, grype (high blocks) |
| 3 | Deployed to staging through the pipeline, E2E pass | Yes | Playwright sign-in and sign-out against staging (run 50539319460 and later) |
| 4 | Each gate statement proven | **Partly** | See "Gate statements" |
| 5 | Threat model current, no open high/critical, cross-tenant tests | Yes | Threat model current (TM-001 … TM-046). No tenant-scoped endpoints yet (Phase 1), so no cross-tenant tests are due. The Phase 0 threat tests run repeatedly (#51): a PR's OIDC token refused by the deploy and apply roles (CI, every PR); state and log buckets refuse plain HTTP (`verify-aws`); gitleaks refuses a seeded key and email (CI); the load balancer internal and unreachable from the internet (every deploy, first in run 50685468911). The budget alert cannot be test-sent; `verify-aws` checks the budget and brake |
| 6 | Logs, metrics, traces, alarms, runbooks for new components | Yes | Decision 0031; `docs/runbooks/alarms.md`, `restore-drill.md`, `temporary-environments.md` |
| 7 | Rollback exercised | Yes | Image rollback in every deploy; database point-in-time restore drill run 50660483772 (3/3 migrations, 1 handled message, copy deleted) |
| 8 | README, decisions, plan copy, OpenAPI updated | Yes | Decisions 0029–0031 with Amended lines; OpenAPI generated from the API |

## Skipped or deferred (owner-approved only)

| Item | Why | Owner approval |
| --- | --- | --- |
| Spike S1 (agent task set) | Needs a token budget (Q10), not set | [0032](../decisions/0032-phase-0-deferrals.md), 2026-12-20 |
| Alert-rule proofs beyond the error alarm | Each needs a deliberate action, several by the owner in the console | [0032](../decisions/0032-phase-0-deferrals.md), 2026-12-20 |
| Domain `shipsure.se` (candidate) | Not needed by the demo; CloudFront's default domain works (decision 0026) | Open |

## Owner tasks

| Task | Done / Open |
| --- | --- |
| Approve the Phase 0 plan | Done 2026-12-18 |
| Create the AWS account (Free plan) | Done 2026-12-19 |
| Confirm the security and ops alert emails | Done 2026-12-20 |
| Confirm the alarm-drill email | Done 2026-12-20 |
| Turn on root MFA | **Open** |
| Token budget for spikes and the eval suite (Q10) | **Open** |
| Trademark check; buy `shipsure.se` | **Open** |
| Record the sign-up date and credit balance in `private/aws-accounts.md`; upgrade-or-close checkpoint around 2027-05-19 | Open (as far as the agent knows) |
| Free disk space on the build machine (`colima delete -f && colima start`) | Open |

## Known risks

- **One account** (decision 0029): no account boundary between environments and logs. IAM boundaries, tag-based isolation (now explicit, #48) and alarms make crossing harder, not impossible. Checkpoint: back to an organisation before Phase 2.
- **Free plan limits**:
  - one region;
  - fewer RDS instances than the quota shows (a third is refused, so the restore drill needs staging down);
  - the plan ends after six months.
- **Hidden-failure history.** Until #47, most workflow steps that piped into `tee` could pass on failure. Results recorded since #40 were checked against the log contents; earlier runs were re-read for the ones the gate relies on (staging run 6).
- **Telemetry metrics** go to CloudWatch's OTLP endpoint, which AWS does not document for alarms. The alarms use AWS's own metrics instead (decision 0031).
- **GitHub provider downloads** once failed with 403 (a rate limit). No cache yet.
- **The build machine's disk** is nearly full; local Docker broke once.

## Owner approval

<!-- The owner writes "Phase 0 approved" here. The agent never writes this line. -->

Phase 0 approved — 2026-12-21
