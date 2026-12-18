# 0011. Owner answers to the Phase 0 questions

- Status: Accepted
- Date: 2026-12-18
- Deciders: owner
- Plan sections affected: `13-hosting-models-isolation-and-regions.md`, `21-open-decisions-and-risks.md` (private)

| # | Question | Answer |
| --- | --- | --- |
| Q1 | Product and repository name | **Shipsure**, repository `shipsure` ([0015](0015-product-name-shipsure.md)) |
| Q2 | GitHub organisation | `shipsures`; platform repository `shipsures/shipsure` (owner, 2026-12-18) |
| Q3 | AWS organisation | Does not exist. The owner creates it (management account) by following `docs/runbooks/aws-bootstrap.md` |
| Q4 | First AWS region | `eu-north-1` (Stockholm), from the Swedish-market decision ([0012](0012-swedish-market-first.md), [0014](0014-region-eu-north-1.md)) |
| Q5 | Domain | Not yet bought. **The owner buys it** (purchases need the owner). DNS will be hosted in Route 53 |
| Q6 | Monthly development budget | About **USD 60** per month, with ephemeral environments ([0013](0013-development-budget.md)) |
| Q7 | Alert email | the owner's alert address (`ALERT_EMAIL`) (security findings, budgets, alarms) |
| Q8 | Anthropic and Stripe credentials | Stored in **AWS Secrets Manager** only, entered by the owner, never pasted into chat |
| Q9 | First customer segment | **Agencies and freelancers** (plan's recommendation), in Sweden |

## Consequences

- AWS requires a unique root email per account. Use Gmail plus-addressing, for example `<alert-address with +aws-<account> suffix>`, `<alert-address with +aws-<account> suffix>`; mail still arrives in the same inbox. Recorded in the bootstrap runbook.
- Plan open decisions #6 and #8 are resolved.
