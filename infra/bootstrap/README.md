# infra/bootstrap

Organisation-wide foundations (milestone M0.5, decision [0023](../../docs/decisions/0023-aws-foundations-design.md)): SCPs, the organisation trail, the log archive, GuardDuty, Security Hub, Config, IAM Access Analyzer, budgets and the budget brake, GitHub OIDC roles for CI, account baselines and one VPC per control-plane environment.

It runs against the **management account** and reaches member accounts by assuming a role.

## Local files (git-ignored, never commit)

| File | Holds | Start from |
| --- | --- | --- |
| `bootstrap.auto.tfvars` | Account ids, alert email, anomaly monitor ARNs | `bootstrap.example.tfvars` |
| `backend.hcl` | State bucket and KMS key (after the first apply) | `backend.example.hcl` |
| `backend_override.tf` | `backend "local" {}`, only before the first apply | — |

## Commands

Sign in first: `aws sso login --sso-session shipsure`.

Inside this repository mise sets `AWS_PROFILE=shipsure-mgmt-ro`. Applies need the admin profile, set **after** mise's environment:

```bash
mise exec -- env AWS_PROFILE=shipsure-mgmt-admin tofu plan -out=bootstrap.tfplan
mise exec -- env AWS_PROFILE=shipsure-mgmt-admin tofu apply bootstrap.tfplan
```

## First apply (one time, owner-approved)

The pipeline that normally applies this stack does not exist until M0.7, and its OIDC roles are created here. So the first apply runs once from the owner's machine with the admin SSO profile (decision 0023):

1. `backend_override.tf` present → `tofu init` → `tofu plan -out=bootstrap.tfplan` → owner reviews → `tofu apply bootstrap.tfplan`.
2. Confirm the SNS subscription email ("AWS Notification - Subscription Confirmation").
3. Create `backend.hcl` from the outputs (`tofu output -raw state_bucket`, `tofu output -raw state_kms_key_arn`), delete `backend_override.tf`, then `tofu init -migrate-state -backend-config=backend.hcl` and delete the local `terraform.tfstate*` files once the state is in S3.
4. From then on, every change goes through a pull request: CI plans with `shipsure-ci-bootstrap-plan` (member role `shipsure-ci-plan-readonly`) and applies with `shipsure-ci-bootstrap-apply` from the protected `aws-bootstrap` environment (M0.7).

## Changing protected things

The `shipsure-protect-security-baseline` SCP stops member accounts from disabling the security services or changing the log bucket, except through `OrganizationAccountAccessRole`, the role this stack uses. Removing protections needs a decision note.

The budget brake (`shipsure-budget-brake`) is attached to the Platform OU automatically at 100% of the budget. To lift it, detach the policy from the Platform OU in AWS Organizations once the cause is understood, and note it in `CURRENT_MILESTONE.md`.
