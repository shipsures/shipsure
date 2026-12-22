# 2026-12-22 · fix/config-daily-recording

## Done

- **#65 worked:** the deploy after it (run 51012030291) got past the GitHub check's IAM simulation, but every create in the runtime apply was refused with an explicit deny from `shipsure-budget-brake`.
  - The monthly budget's brake fired on December's usage of USD 16.88, of which AWS Config was USD 12.30, all from continuous recording of temporary environments.
  - Owner decision (2026-12-22): Config records daily, and the owner lifts the brake.
- **Decision [0042](../decisions/0042-config-daily-recording.md):** `recording_frequency = "DAILY"` in the account baseline.
- 0041 is marked accepted (PR #63).

## Next

1. **After the merge:**
   1. the owner approves `bootstrap-apply`;
   2. the owner lifts the brake, with the commands in the PR description;
   3. rerun the staging deploy.
2. On the next deploys, measure Config's cost per deploy (Cost Explorer, usage type `EUN1-ConfigurationItemRecorded`).
3. Then record the M1.5 and M1.6 staging results.
