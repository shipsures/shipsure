# Milestone refresh: Phase 0 ready for the owner except root MFA

- `CURRENT_MILESTONE.md` rewritten from the progress notes of #36–#52. It was last refreshed after M0.5 (#36), with no other pull request open (`AGENTS.md` §10).
- Phase 0 report:
  - the threat-test row moved into the definition of done as proven (#51); the load-balancer check passed in staging run 50685468911 (`load balancer is internal`, `resolves only to private addresses`, `a direct request from the internet does not connect`);
  - the summary now names the one open item: root MFA.

## 2026-12-21: owner approval

- The owner wrote "Phase 0 approved — 2026-12-21" in the report in their own commit; the agent only pushed it.
- `mise run verify-aws` on 2026-12-21: still `FAIL Root: MFA on, no access keys (root has no MFA)`. The report, roadmap and milestone record that root MFA was open at approval and remains an owner item.
- Roadmap: Phase 0 approved. `CURRENT_MILESTONE.md`: Phase 1 planning (threat model update, then `phase-1-plan.md` for approval).
