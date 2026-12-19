# 0008. AWS multi-account structure

- Status: Accepted; **suspended by [0029](0029-demo-build-one-free-account.md)** (one standalone account for the demo) until Shipsure returns to an organisation
- Date: 2026-12-18
- Deciders: brief (§5 Accounts and access, §7 Environments)
- Plan sections affected: `19-build-roadmap.md` (Phase 0), `13-hosting-models-isolation-and-regions.md`

## Context

Plan Phase 0: "Create the cloud accounts: control plane, shared workloads and development." Brief: separate accounts for management, log archive, security tooling, control plane (dev, staging, production) and workloads (dev, production), under AWS Organizations with SCPs.

## Decision

| Account | Purpose | Created in |
| --- | --- | --- |
| management | Organizations, IAM Identity Center, billing; nothing else runs here | Phase 0 (owner, by hand) |
| log-archive | Org CloudTrail, Config history, access logs | Phase 0 |
| security | GuardDuty, Security Hub, Access Analyzer delegated admin | Phase 0 |
| cp-dev | Control plane, dev | Phase 0 |
| cp-staging | Control plane, staging (highest CP env until Phase 4) | Phase 0 |
| cp-prod | Control plane, production | **Start of Phase 4** |
| wl-dev | Workloads, dev: spikes, sandboxes, conformance tests | Phase 0 |
| wl-prod | Workloads, production: shared-model customer apps | Phase 2 |

- People sign in through IAM Identity Center with MFA. No IAM users, no access keys. CI uses OIDC roles.
- Each account creation is an action that requires the owner's explicit go-ahead (brief §9).
- Phase 5 dedicated accounts sit in their own OU.

## Consequences

The default organisation account limit (plan cites 10) is close to this count plus Phase 5 dedicated accounts; request an increase before Phase 5, with owner approval.

## Alternatives considered

The plan's three accounts; insufficient for the brief's security requirements.
