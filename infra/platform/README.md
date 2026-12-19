# Platform stacks

Each environment (dev, staging) has two layers with separate state (decision 0025):

| Layer | Folder | State key | Lives |
| --- | --- | --- | --- |
| base | `base/` | `platform/<env>/base/terraform.tfstate` | Always (about USD 1 per month: one KMS key) |
| runtime | `runtime/` | `platform/<env>/runtime/terraform.tfstate` | Only while needed, then destroyed (about USD 0.21 per hour); every resource carries an `expires-at` tag |

One configuration serves both environments; the environment comes from variables.

## Running locally (owner, admin SSO profile)

```bash
cp ../backend.example.hcl ../backend.staging-base.hcl    # git-ignored; fill in the state bucket and key
cp base.example.tfvars staging.tfvars                    # git-ignored; fill in the account id
mise exec -- tofu init -backend-config=../backend.staging-base.hcl
mise exec -- env AWS_PROFILE=shipsure-cp-staging-admin tofu plan -var-file=staging.tfvars -var deploy_role_arn=
```

The state lives in the management account, so a local run needs access to both accounts. In CI the pipeline uses the `shipsure-ci-deploy-<env>` roles from `infra/bootstrap/ci_deploy.tf` and passes `deploy_role_arn`.

Account ids and other account-specific values never go in this folder (decision 0016).
