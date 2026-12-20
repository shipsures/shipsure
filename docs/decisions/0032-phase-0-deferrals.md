# 0032. Phase 0 deferrals: spike S1 and the alert-rule proofs

- Status: Accepted (owner's answers in the session of 2026-12-20; recorded when the owner merges the pull request that adds this note)
- Date: 2026-12-20
- Deciders: owner
- Amends: `docs/phases/phase-0-plan.md` (M0.5 acceptance, M0.6), `docs/phases/phase-0-report.md`

## Context

The Phase 0 report draft (M0.10) lists the open items. Two need the owner's decision:

- **M0.6 spikes.** S1 measures the coding agent on a fixed task set. It needs Claude API tokens, a budget outside the AWS credits (open question Q10). S2 (AgentCore Runtime in `eu-north-1`) and S3 (the worker applying and destroying a per-app stack) run on the AWS credits.
- **M0.5 "each alert rule is proven once".** The worker error alarm is proven end to end: the alarm drill, run 50654398322, and the owner received the email. The trail and EventBridge alerts need deliberate actions to fire: root sign-in, sign-in without MFA, IAM change outside CI, an Organizations change, trail or Config stopped, a security group opened to the world, KMS key deletion scheduled. Several need the owner in the console.

## Decision

1. **M0.6:** run **S2 and S3** in Phase 0, on the AWS credits, in the one account (S3 in a throwaway VPC that is destroyed afterwards, decision 0029). **S1 is deferred** until the owner sets a token budget (Q10). It runs before Phase 1's agent work depends on its findings.
2. **Alert-rule proofs are deferred to Phase 1.** The alarm path itself (alarm → `shipsure-ops-alerts` → the owner's email) is proven. The rules exist in code, are reviewed, and their metric filters and event patterns are visible in `infra/bootstrap/alerts.tf`.

## Consequences

- The Phase 0 gate can be met without S1 and without the remaining alert proofs; the report lists both as owner-approved deferrals with this note as the approval.
- Phase 1 starts with: S1 (once Q10 is answered), and a guided alert-proof run with the owner.
- Risk accepted for now: an alert rule with a wrong pattern would stay silent until it is proven. The rules match AWS's documented CloudTrail event names. The security group and KMS rules can be proven by the agent without owner actions, and are done first in Phase 1.
