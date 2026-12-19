# infra/bootstrap

Foundations of the one AWS account (milestone M0.5, decision [0029](../../docs/decisions/0029-demo-build-one-free-account.md), which replaces the organisation design in 0023):

- the state bucket and its KMS key (which also encrypts the logs);
- the account trail and the AWS Config history in a log bucket that only admins may delete from;
- the AWS Config managed rules that stand in for Security Hub;
- security alerts by email: EventBridge rules on CloudTrail events in eu-north-1 and us-east-1;
- the USD 15 budget, the budget brake and a cost anomaly monitor;
- GitHub OIDC and the CI roles, with the CI permissions boundary in place of service control policies;
- the owner's read-only role;
- one VPC per platform environment.

## Local files (git-ignored, never commit)

| File | Holds | Start from |
| --- | --- | --- |
| `bootstrap.auto.tfvars` | Account id, alert email | `bootstrap.example.tfvars` |
| `backend.hcl` | State bucket and KMS key (after the first apply) | `backend.example.hcl` |
| `backend_override.tf` | `backend "local" {}`, only before the first apply | — |

## Commands

Sign in first: `mise exec -- aws login --profile shipsure-demo`. Inside this repository mise sets `AWS_PROFILE=shipsure-readonly`; plans and applies need the full-access profile, set **after** mise's environment:

```bash
mise exec -- env AWS_PROFILE=shipsure-demo tofu plan -out=bootstrap.tfplan
mise exec -- env AWS_PROFILE=shipsure-demo tofu apply bootstrap.tfplan
```

## First apply (one time, owner-approved)

The OIDC roles CI uses are created here, so the **first** apply runs once from the owner's machine, after the owner has reviewed the plan (decisions 0023, 0029):

1. `backend_override.tf` present → `tofu init` → `tofu plan -out=bootstrap.tfplan` → owner reviews → `tofu apply bootstrap.tfplan`.
2. Confirm the **two** SNS subscription emails ("AWS Notification - Subscription Confirmation"), one for eu-north-1 and one for us-east-1.
3. Create `backend.hcl` from the outputs (`tofu output -raw state_bucket`, `tofu output -raw state_kms_key_arn`), delete `backend_override.tf`, then `tofu init -migrate-state -backend-config=backend.hcl` and delete the local `terraform.tfstate*` files once the state is in S3.
4. Set the GitHub secrets from `tofu output -json ci_role_arns` (see `docs/runbooks/temporary-environments.md`), set the repository variable `AWS_ACCOUNT_READY=true`, and re-enable the `reaper` and `drift` workflows.
5. Add the read-only profile to `~/.aws/config`, with the account id from `private/aws-accounts.md`:
   ```ini
   [profile shipsure-readonly]
   role_arn = arn:aws:iam::<ACCOUNT_ID>:role/shipsure-readonly
   source_profile = shipsure-demo
   region = eu-north-1
   ```
6. From then on, every change goes through a pull request: CI plans with `shipsure-ci-plan-readonly` and applies with `shipsure-ci-bootstrap-apply` from the protected `aws-bootstrap` environment.

## Changing protected things

The CI boundary (`policies/ci-boundary.json.tftpl`) stops every CI role except bootstrap apply from creating IAM users or keys, touching Organizations, Control Tower or the account (that would end the Free plan credits), stopping the trail or Config, weakening the state and log buckets, changing the guardrails, and working outside eu-north-1 (us-east-1 only for the CloudFront edge and reads). Loosening it needs a decision note.

The budget brake (`shipsure-budget-brake`) is attached to the deploy roles automatically at 100% of the budget. To lift it, detach the policy from `shipsure-ci-deploy-dev` and `shipsure-ci-deploy-staging` in IAM once the cause is understood, and note it in `CURRENT_MILESTONE.md`.
