# Phase 0 cost estimate

- Status: **Accepted by the owner 2026-12-18**
- Date: 2026-12-18
- Budget: about USD 60 per month for AWS, with temporary non-production environments ([0013](../decisions/0013-development-budget.md))
- Region: `eu-north-1` (Stockholm)
- **Amended 2026-12-19 ([0029](../decisions/0029-demo-build-one-free-account.md)):** the build now runs in one standalone account on the AWS Free plan. The budget becomes **about USD 15 a month of credits**. See [Free plan (decision 0029)](#free-plan-decision-0029). That section replaces the foundations and totals below while the account is on the Free plan. The unit prices still apply.

## Method

Unit prices come from the **official AWS Price List** files for `eu-north-1`, downloaded 2026-12-18 (`https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/<service>/current/region_index.json`; file versions dated 2026-10-19 to 2026-12-17). They are list prices in USD, before tax, without free-tier credits. Re-run `scripts/aws-price-lookup.py` to refresh them.

Three items were **not** in the Stockholm files and come from the plan or memory. They are marked *verify*, and each is small.

Usage figures (hours, check counts, gigabytes) are assumptions. They are listed so the real bill can be compared against them each month.

## Unit prices used (eu-north-1, USD)

| Item | Price |
| --- | --- |
| Fargate ARM vCPU / memory | 0.0356 per vCPU-hour / 0.00392 per GB-hour |
| Application Load Balancer | 0.02394 per hour + 0.0076 per LCU-hour |
| Public IPv4 address | 0.005 per hour |
| Interface VPC endpoint | 0.0105 per endpoint-hour per AZ, + 0.01 per GB |
| NAT gateway | not used |
| RDS PostgreSQL db.t4g.micro | 0.016 per hour single-AZ (0.033 Multi-AZ) |
| RDS gp3 storage | 0.12 per GB-month single-AZ (0.24 Multi-AZ) |
| WAF | 5.00 per web ACL-month + 1.00 per rule-month, prorated hourly; 0.30 per million requests |
| KMS customer managed key | 1.00 per key-month |
| Secrets Manager | 0.40 per secret-month + 0.05 per 10,000 calls |
| Security Hub (CSPM) checks | 0.001 per check (first 100,000 per account per region per month); 30-day free trial |
| AWS Config | 0.003 per configuration item recorded; 0.001 per rule evaluation |
| GuardDuty | 0.0000042 per CloudTrail event; RDS protection 1.00 per vCPU-month; 30-day free trial |
| CloudTrail | first copy of management events free; 0.023 per GB-month extended storage |
| CloudWatch | logs 0.54 per GB ingested, 0.028 per GB-month stored; 0.30 per custom metric-month; 0.10 per alarm-month (first 10 metrics, 10 alarms and 5 GB of logs free) |
| S3 Standard | 0.023 per GB-month |
| ECR | 0.10 per GB-month |
| SQS | first 1 million requests per month free |
| EventBridge Scheduler | first 14 million invocations free |
| Cognito Essentials / Lite | 0.015 / 0.0055 per monthly active user |
| AWS Budgets | free; action-enabled budgets free for the first 62 budget-days |
| AgentCore Runtime (consumption, v2) | 0.1276 per vCPU-hour + 0.0169 per GB-hour; no CPU charge while waiting on I/O |
| Route 53 hosted zone | about 0.50 per zone-month (*verify*: not in the Stockholm file) |
| CloudWatch dashboard | first 3 free, then about 3.00 per dashboard-month (*verify*) |
| CloudFront | negligible at Phase 0 traffic (*verify* the free allowance) |

## One running environment (cp-dev or cp-staging)

Non-production layout: one AZ for the tasks and endpoints (the ALB still needs two subnets, so two public IPv4 addresses), no NAT gateway, the smallest sizes.

| Part | Assumption | Per hour | If always on (730 h) |
| --- | --- | --- | --- |
| ALB | 1 ALB, about 1 LCU | 0.0315 | 23.02 |
| Public IPv4 | 2 addresses for the ALB | 0.0100 | 7.30 |
| VPC endpoints | 7 interface endpoints (ECR api, ECR dkr, Logs, Secrets Manager, SQS, KMS, STS) in 1 AZ; S3 gateway endpoint free | 0.0735 | 53.66 |
| RDS | db.t4g.micro single-AZ, 20 GB gp3 | 0.0193 | 14.08 |
| Fargate | `api`, `worker`, `web`, each 0.25 vCPU / 0.5 GB ARM | 0.0326 | 23.78 |
| WAF | 1 web ACL, 4 rules | 0.0123 | 9.00 |
| **Total** | | **0.179** | **130.84** |

**Conclusion:** two always-on environments would cost about USD 262 a month, before any fixed costs. That confirms the brief's Phase 0 does not fit USD 60 when run always-on, and that option A is needed.

## Monthly estimate under option A

### Running environments

| Item | Assumption | USD / month |
| --- | --- | --- |
| cp-staging | Created on merge, tested, destroyed. About 45 hours up per month (for example 30 merges, batched into windows of about 1.5 hours) | 8.10 |
| cp-dev | Up only for work that needs real AWS; about 40 to 80 hours per month. Day-to-day development runs locally against containers | 7.20 – 14.30 |
| **Subtotal** | | **15 – 22** |

### Always-on foundations (all accounts)

| Item | Assumption | USD / month |
| --- | --- | --- |
| KMS keys | 5 keys: state, log archive, cp-dev, cp-staging, wl-dev | 5.00 |
| Secrets Manager | About 4 secrets (Anthropic, Stripe test, DB credentials while the DB exists) | 1.60 |
| Route 53 | 1 hosted zone (`shipsure.se`) | 0.50 (*verify*) |
| Security Hub | CIS AWS Foundations + Foundational Security Best Practices in 6 accounts; about 1,000–1,700 checks per account per month | 6 – 10 |
| AWS Config | Steady accounts few changes; high-churn types (for example network interfaces created by Fargate) excluded from recording in temporary environments | 2 – 6 |
| GuardDuty | 6 accounts, low event volume; RDS protection only while a DB runs | 2 – 4 |
| CloudWatch | Logs within or near the free 5 GB per account, fewer than 10 custom metrics and 10 alarms per account, 1 dashboard | 1 – 3 |
| CloudTrail, S3, ECR | Org trail (management events free), state and log buckets, images with a lifecycle rule keeping the last 10 | 0.50 – 1 |
| Cognito, SQS, EventBridge, Budgets, Cost Anomaly Detection | Phase 0 volumes are within free allowances | 0 – 0.10 |
| **Subtotal** | | **19 – 31** |

### Total

| | USD / month |
| --- | --- |
| Running environments | 15 – 22 |
| Foundations | 19 – 31 |
| **Expected monthly total** | **about 34 – 53** |

This fits the USD 60 budget with a small margin. The upper end assumes heavy use of dev and many staging runs.

### One-time Phase 0 costs (spikes)

| Spike | Assumption | USD, once |
| --- | --- | --- |
| S1 agent tasks | About 20 hours of AgentCore sandbox time at about half CPU (2 vCPU / 4 GB) | 3 – 6 |
| S2 preview start | About 10 sandbox hours | 2 – 4 |
| S3 per-app stack | A few short-lived stacks in wl-dev | under 2 |
| **Total** | | **about 7 – 12** |

The month the spikes run may come close to USD 60. If needed, the spikes run in a month with little staging use.

## Not covered by the AWS budget

| Cost | Why it matters | Owner decision |
| --- | --- | --- |
| Model tokens (Anthropic) for spikes S1 and the eval suite | Likely the largest variable cost of the spikes | **Q10: set a separate cap** |
| GitHub Actions minutes | Rust builds use many minutes. Public repositories get free minutes; private ones get a monthly allowance that depends on the plan (*verify* current allowance) | Public or private `shipsures/shipsure`? |
| Domains | `shipsure.se` and any English address | Owner buys |

## Cost controls (built in M0.5 and M0.8)

1. **Budgets** per account and for the organisation, alerting the owner's alert address (`ALERT_EMAIL`) at 50%, 80% and 100%; Cost Anomaly Detection on.
2. **Budget action at 100%:** applies a service control policy to the dev and staging accounts that refuses creating ALBs, RDS instances, VPC endpoints and Fargate services until the owner lifts it.
3. **Reaper:** a scheduled job destroys any temporary environment older than its window, and everything non-production every night. It reports what it destroyed.
4. **Tags** `environment`, `owner` and `expires-at` on every resource, with cost allocation tags on, so the bill can be read per environment.
5. **No NAT gateway, single AZ outside production, smallest sizes.** Any change to that needs a decision note.
6. **Monthly check:** the real bill compared to this estimate, recorded in `CURRENT_MILESTONE.md`.

## Risks to this estimate

- **Forgotten resources.** A VPC endpoint set left running costs about USD 54 a month on its own. The reaper and budget action exist for this.
- **Security Hub and Config grow with resource churn.** If they exceed the range, record fewer resource types in temporary accounts or switch those accounts to daily recording (decision note needed, since it weakens detection).
- **Free-tier credits** for new AWS accounts may lower the bill in the first months. They are not counted here (*verify* how they apply to accounts in an organisation).
- **Prices change.** Refresh with `scripts/aws-price-lookup.py` before each phase.

## Free plan (decision 0029)

Added 2026-12-19. Unit prices are the same as above (eu-north-1 list prices). Credits are not subtracted in the tables. They are what pays the totals.

### What the credits must cover

| | |
| --- | --- |
| Credits | USD 100 at sign-up, up to USD 100 more for completing AWS's sign-up activities |
| Plan length | Six months from sign-up, or until the credits are used, whichever comes first. Then the account closes unless the owner upgrades it (the remaining credits carry over) |
| Monthly budget | **USD 15** of actual usage. Six months is USD 90, inside the USD 100 that is certain |

### Always-on foundations (one account)

| Item | Assumption | USD / month |
| --- | --- | --- |
| KMS keys | 3: state and logs, dev, staging | 3.00 |
| AWS Config | Few configuration items in a quiet account; about 8 managed rules, evaluated on change | 0.50 – 2.00 |
| CloudTrail | One trail, management events (first copy free); log storage in S3 | 0.10 |
| S3 and ECR | State, trail logs, images (lifecycle keeps the last 10 per repository) | 0.20 – 0.50 |
| EventBridge, SNS email, Budgets, Cost Anomaly Detection, CloudWatch | Alerts on AWS events and email delivery are within free allowances; logs and metrics under the CloudWatch free tier | 0 – 0.50 |
| GuardDuty, Security Hub, Access Analyzer | Not available on the Free plan | 0 |
| Route 53 zone | None until the domain is bought | 0 |
| **Subtotal** | | **about 4 – 6** |

The old estimate's foundations (USD 19–31) were mostly GuardDuty, Security Hub, Config across six accounts, and five KMS keys. Almost all of that falls away.

### Running environments

A running environment (the runtime layer in decision 0025) costs about **USD 0.21 an hour**. That leaves about USD 9–11 a month, or **about 45–50 runtime hours**, for example:

| Item | Assumption | USD / month |
| --- | --- | --- |
| staging | About 25 pipeline runs of about 40 minutes each (apply, tests, rollback drill, destroy); merges are coalesced so runs do not queue up | 3.50 |
| dev | Up to about 25 hours, only on request | up to 5.25 |
| **Subtotal** | | **about 9** |

### Total on the Free plan

| | USD / month |
| --- | --- |
| Foundations | 4 – 6 |
| Running environments | about 9 |
| **Expected** | **about 13 – 15** |

### Spikes (M0.6)

The spikes' one-time AWS cost (USD 7–12 above) is more than half a month's budget. They run in a month with few staging runs, or the owner raises that month's budget. Model tokens are separate (Q10).

### Controls

- The **USD 15 budget** alerts at 50%, 80% and 100%; at 100% the brake policy stops the deploy roles from creating costly resources.
- **Watch the credit balance** in Billing and Cost Management → Credits once a month. Record it in `CURRENT_MILESTONE.md` together with the date the plan ends.
- The **reaper** stays. A forgotten runtime costs about USD 5 a day, a third of the monthly budget.
