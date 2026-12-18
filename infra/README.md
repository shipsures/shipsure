# infra

All infrastructure is OpenTofu (decision 0003). No console changes outside `docs/runbooks/aws-bootstrap.md`. Plans are posted on pull requests and applies run only from the pipeline.

| Folder | Contents | Arrives |
| --- | --- | --- |
| `bootstrap/` | Organisation guardrails: state backend, KMS keys, OIDC roles, service control policies, budgets, CloudTrail, GuardDuty, Security Hub, Config | M0.5 |
| `platform/` | Control-plane stacks per environment: `base` (always on) and `runtime` (temporary), decision 0025 | M0.8 |
| `modules/` | Reusable modules, including the per-app stack | M0.5, Phase 2 |

Account ids, email addresses and other personal or account-specific values never go in this folder. They come from git-ignored `*.auto.tfvars` files locally and GitHub Actions variables in CI (decision 0016).
