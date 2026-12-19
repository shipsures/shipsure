# 0022. Four member accounts for now; wl-dev deferred

- Status: Superseded by [0029](0029-demo-build-one-free-account.md)
- Date: 2026-12-18
- Deciders: owner
- Plan sections affected: none; adjusts the timing in [0008](0008-aws-account-structure.md)

## Context

The new organisation's "Maximum number of accounts" quota is **5** (read from Service Quotas on 2026-12-18). Creating `shipsure-wl-dev` failed with "You have exceeded the allowed number of AWS accounts." The organisation has the management account plus four members: `log-archive`, `security`, `cp-dev`, `cp-staging`.

The owner chose not to request a quota increase now.

## Decision

- Phase 0 continues with **four member accounts**. `shipsure-wl-dev` is not created yet.
- M0.5 builds the foundations in the existing accounts only. Nothing in M0.5 needs `wl-dev`.
- **Before M0.6** (the spikes), the owner chooses one of:
  1. **Request the quota increase** (free) and create `wl-dev` as decision 0008 says. Recommended, because Phase 2 needs `wl-prod` (account 6) and Phase 4 needs `cp-prod` (account 7) in any case.
  2. **Run the throwaway spikes in a temporary, isolated VPC in `cp-dev`**, destroyed after each spike. This departs from the brief ("the workloads development account", §7 step 6) and weakens threat TM-005 (sandboxes never in a control-plane account), so it needs its own decision note.
- Merging `log-archive` and `security` to free a slot was considered and rejected: the brief lists them as separate accounts, and merging lets security tooling alter the log archive.

## Consequences

- The brief's account structure cannot be completed within a 5-account quota. The increase is needed by Phase 2 at the latest.
- The runbook (Step 7) now explains the quota and how to request an increase.
