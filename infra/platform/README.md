# Platform stacks

Each environment (dev, staging) has two layers with separate state (decision 0025), all in the one account (decision 0029):

| Layer | Folder | State key | Lives |
| --- | --- | --- | --- |
| base | `base/` | `platform/<env>/base/terraform.tfstate` | Always (about USD 1 per month: one KMS key) |
| runtime | `runtime/` | `platform/<env>/runtime/terraform.tfstate` | Only while needed, then destroyed (about USD 0.21 per hour); every resource carries an `expires-at` tag |

One configuration serves both environments; the environment comes from variables. Every resource is named `shipsure-<env>-…` and tagged `environment = <env>`; each environment's deploy role may not change resources tagged for the other one.

## Running locally (owner)

```bash
cp ../backend.example.hcl ../backend.staging-base.hcl    # git-ignored; fill in the state bucket and key
cp base.example.tfvars staging.tfvars                    # git-ignored; fill in the account id
mise exec -- tofu init -backend-config=../backend.staging-base.hcl
mise exec -- env AWS_PROFILE=shipsure-demo tofu plan -var-file=staging.tfvars
```

In CI the pipeline assumes `shipsure-ci-deploy-<env>` (from `infra/bootstrap/deploy_roles.tf`) straight from GitHub's OIDC token and leaves `deploy_role_arn` empty.

Account ids and other account-specific values never go in this folder (decision 0016).
