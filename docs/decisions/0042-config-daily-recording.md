# 0042. AWS Config records daily while on the Free plan

- Status: Accepted (PR #66, 2026-12-22)
- Date: 2026-12-22
- Deciders: owner (chose "daily Config, lift the brake", 2026-12-22)
- Amends: [0029](0029-demo-build-one-free-account.md) (detection on the Free plan: AWS Config managed rules)

## Context

- **The brake fired.** On 2026-12-22 the monthly budget's brake (USD 15 of usage, credits not counted, 0029) attached `shipsure-budget-brake` to both deploy roles, and the next staging deploy was refused.
- **December's usage was USD 16.88.** AWS Config accounted for USD 12.30 of it:
  - 3,975 recorded configuration items at USD 0.003, USD 11.93;
  - 373 rule evaluations, USD 0.37.
- **The cost came from three days:** 2026-12-19 to 2026-12-21, the days of the M1.3 to M1.6 deploys.
- **Why so many items:** Config records every change continuously, and each temporary environment creates and destroys a few hundred resources (security group rules, endpoints, roles, tasks, load balancers).
- **The credits pay for it**, but the budget exists to show and cap what the credits are spent on.

## Decision

1. **Daily recording.** AWS Config records with `recording_frequency = "DAILY"`: each changed resource at most once a day, not on every change (`infra/modules/account-baseline`, set in `infra/bootstrap/baselines.tf`).
   - Network interfaces stay excluded. *(Amended by [0049](0049-config-records-lasting-resources.md): more resource types that only temporary environments create are excluded.)*
   - The nine managed rules (0029) keep running. Rules triggered by changes now see the daily record, so a non-compliant resource can go up to a day before it shows.
2. **The real-time alerts stay as they are.** The CloudTrail-based EventBridge alerts (root sign-in, IAM and key changes, security groups open to the world) do not depend on Config.
3. **Lifting the brake.** The owner lifts the brake by hand once the cause is understood (`infra/bootstrap/budgets.tf`):
   - the owner detaches `shipsure-budget-brake` from `shipsure-ci-deploy-dev` and `shipsure-ci-deploy-staging`;
   - it is noted in `CURRENT_MILESTONE.md`;
   - December then goes over the USD 15 by the cost of the remaining deploys (paid from the credits).
4. **Review.** Continuous recording returns with the move back to an organisation (0029 checkpoint, before Phase 2) or production. That needs its own decision note.

## Consequences

- Config costs per deploy fall from about USD 2–4 to well under USD 1. The first deploys after this change measure it, and the progress note records it.
- A configuration drift shows in Config up to 24 hours later. On a demo account with temporary environments, the CloudTrail alerts and the CI scans (Checkov, Access Analyzer) are the faster controls.
