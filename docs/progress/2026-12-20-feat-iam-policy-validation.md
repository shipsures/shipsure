# Access Analyzer policy validation and the credential-report check (decision 0029, Phase 0 gate)

**Why**
- Decision 0029 replaced IAM Access Analyzer (not on the Free plan) with Access Analyzer **policy validation in CI**, and SCPs with a **scheduled credential-report check**. The Phase 0 gate names both. Neither had been built; this was found while preparing the Phase 0 report.

**Done**
- `scripts/validate-iam-policies.py`:
  - reads `tofu show -json`; validates every policy the plan writes (identity policies, role trust policies, bucket, key, topic, log, ECR and SQS resource policies) with `aws accessanalyzer validate-policy`;
  - prints one line per finding and **fails on ERROR or SECURITY_WARNING**; fails closed if validation cannot run;
  - runs after every plan, before every apply: `ci` (bootstrap and platform plans), `deploy` (runtime), `platform-base` and `bootstrap-apply`;
  - the deploy roles get `access-analyzer:ValidatePolicy`, a read that stores nothing.
- `scripts/check-credential-report.py`: generates the IAM credential report and fails on any IAM user, any active access key or any IAM password. It prints counts only. It runs daily in `drift` (05:17 UTC).

**What the first validation run found (4 blocking findings), fixed here**
1. **CI boundary** (`IAM_PERMISSIONS_MANAGEMENT_WITH_STAR_IN_RESOURCE`, `PASS_ROLE_WITH_STAR_IN_ACTION_AND_RESOURCE`). It opened with "Allow \* on \*". It now allows:
   - everything except IAM;
   - IAM reads (and `GenerateCredentialReport`);
   - IAM writes **only on `role/shipsure-runtime/*`**;
   - `PassRole` only for runtime roles to `ecs-tasks.amazonaws.com`;
   - service-linked roles only for ECS, ELB, RDS and CloudFront VPC origins.

   That matches what the deploy roles need, and is stricter than before. The guard statement now also protects `policy/shipsure-ci-*`.
2. **Deploy roles' isolation deny** (`DENY_WITH_UNSUPPORTED_TAG_CONDITION_KEY_FOR_SERVICE`, both roles). Wildcards such as `rds:Modify*` and `ec2:Delete*` matched many actions whose resources do not support `aws:ResourceTag`. For those actions the deny **never applied**.
   - The actions are now explicit, generated from AWS's Service Authorization Reference by `scripts/tag-checkable-actions.py` into `infra/modules/deploy-role/isolation_actions.tf`. EC2 is limited to the resource types the platform uses.
   - 252 actions in two managed policies per role (`shipsure-ci-deploy-<env>-isolation-*`, about 4,300 characters each). The inline policy budget (10,240) could not hold them.

**Verified**
- Bootstrap plan (read-only, local, owner's sign-in): 27 policies, **0 blocking findings** (before the fix: 4). Plan: 8 to add, 3 to change, 0 to destroy. Remaining: warnings and suggestions only. `SPECIFIC_GITHUB_REPO_AND_BRANCH_RECOMMENDED` does not apply: the trust is bound to GitHub environments.
- Platform base plans, dev and staging: 4 policies each, 0 blocking.
- Runtime plan (dev, placeholder images): 8 policies, 0 blocking. The execution role's policy is only known at apply, so the deploy run checks it.
- `check-credential-report.py` against the account: 1 row (root), 0 findings. Its `findings()` logic was tested with root keys, a user, a user key and a user password.
- `tofu validate`, `tofu fmt`, zizmor.

**After the merge**
- The owner approves `bootstrap-apply` **before** the next staging run uses the new check: until it is applied, the deploy role lacks `ValidatePolicy` and the deploy fails closed. If a staging run fails on that, re-run it after the apply.
- Then `mise run verify-deploy-roles`: the simulator must still show the same 64 results with the new boundary and managed policies.
