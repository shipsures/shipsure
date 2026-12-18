# M0.8 step 8: base layer pipeline; deploy roles applied and proven

**Done**
- Deploy roles applied (#23): `bootstrap-apply` "10 added, 0 changed, 0 destroyed", approved by the owner.
- `mise run verify-deploy-roles` (`scripts/verify-deploy-roles.sh`): 14 cases per account with the IAM policy simulator, organisation SCPs included. All pass in dev and staging:
  - allowed: creating a runtime role with the boundary, passing it to ECS tasks, creating an ECS cluster, creating this environment's bucket;
  - denied: a role without the boundary or outside `/shipsure-runtime/`, changing the deploy role or the boundary, reading a secret value, starting EC2, deleting the VPC, ECS exec, writing another bucket, passing a role to Lambda.
  - The simulation sets the region (`aws:RequestedRegion=eu-north-1`): without it the region guardrail SCP denies everything.
- GitHub environments `dev` and `staging`, deployable from `main` only, each with `AWS_CI_DEPLOY_ROLE_ARN`. Repository secrets `PLATFORM_<ENV>_BASE_TFVARS` and `PLATFORM_<ENV>_BASE_BACKEND_HCL` (account ids stay out of the repository).
- `ci.yml` job `platform-plan`: read-only plans of both environments' base layers on every same-repository pull request, posted as one comment per environment (`scripts/pr-comment.sh`, which also replaces `--edit-last` for the bootstrap plan so the comments cannot overwrite each other).
- `platform-base.yml`: applies the base layer of dev and staging after a merge (or on demand), each in its own GitHub environment.
- `bootstrap-apply` now runs only for the modules the bootstrap uses (not for `platform-base`).

**Next**
- After merge: run `platform-base` (first spend: about USD 1 per month per environment).
- The runtime layer.
