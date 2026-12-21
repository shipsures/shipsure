# Phase 1 planning: threat model v1, decision 0033, phase-1-plan

- **Owner answers (2026-12-21):**
  - keep the build free for now (Q10 stays open);
  - Phase 1 sandboxes in the one account, testers only;
  - app repositories in a separate GitHub organisation.

  Recorded in decision 0033 (Proposed).
- **Model access checks:**
  - Claude on Bedrock: a one-call test with the owner's approval was refused (`AccessDeniedException … not available for this account`); nothing was billed.
  - Azure: community answers say Claude cannot be deployed on free trials. The owner wants to try the Azure 30-day trial; planned as the first step of M1.8, signed up only then.
- **Costs so far** (Cost Explorer, 2026-12-19 to 12-21): about USD 2.7 of usage, all offset by credits. AgentCore (spike S2) does not show yet. M1.0 checks it, because AWS's Free Tier page lists AgentCore as "Paid plan exclusive".
- **Threat model v1:**
  - new boundary B13 (sandbox egress) and threats TM-047 to TM-054;
  - TM-005 and TM-011 updated;
  - stale Phase 0 statuses refreshed (TM-019, 020, 021, 031, 032, 033, 035, 038, 039, 044).
- **Plan changes:**
  - `docs/phases/phase-1-plan.md`: M1.0 to M1.10. M1.8 and M1.9 are blocked on model access, and the gate cannot be met while the build stays free;
  - Amended lines in plan sections 09 and 19;
  - roadmap: Phase 1 plan proposed.
- **Next:** the owner reviews and approves the plan and 0033, or asks for changes. Then M1.0.
- **Still open:** root MFA (owner).
