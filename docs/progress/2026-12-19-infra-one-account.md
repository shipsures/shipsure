# M0.5 again: foundations for the one account (decision 0029)

**Done**
- `infra/bootstrap` rewritten for one account, with no organisation, service control policies, GuardDuty, Security Hub or Access Analyzer:
  - state bucket; one KMS key for the state and the logs;
  - account trail (multi-Region, validated, KMS) into a log bucket that only `shipsure-ci-bootstrap-apply` and the owner's role may delete from or unprotect;
  - AWS Config with 9 managed rules: root MFA, no root key, S3 public access block, RDS encrypted and not public, trail multi-Region and validated, EBS default encryption, no open SSH;
  - security alerts by email, all in eu-north-1 (decision 0030): root sign-in, sign-in without MFA, IAM changes outside CI and any Organizations write come from CloudWatch alarms on the trail's log group; trail or Config stopped, security group opened to the world and KMS key deletion outside CI come from EventBridge rules;
  - USD 15 budget with credits excluded; a brake that attaches `shipsure-budget-brake` to the deploy roles at 100%; a cost anomaly monitor;
  - GitHub OIDC with `shipsure-ci-plan-readonly`, `shipsure-ci-bootstrap-apply` and `shipsure-ci-deploy-<env>`;
  - the **CI boundary** (`policies/ci-boundary.json.tftpl`) on every CI role except bootstrap apply;
  - `shipsure-readonly` for the owner, assumable from `AccountFullAccessRole`;
  - one VPC each for dev and staging, tagged with their environment.
- `infra/modules/deploy-role`:
  - each deploy role is assumed straight from GitHub OIDC (no role chaining);
  - each role reads and writes only `platform/<env>/` in the state;
  - runtime roles go under `/shipsure-runtime/<env>/` with `shipsure-<env>-runtime-boundary`;
  - the role is denied changes to anything tagged for another environment or `shared` (tag-based, where the service supports it).
- `platform-runtime` uses the environment's own role path and boundary. `account-baseline` no longer makes a CI plan role.
- Workflows:
  - `deploy.yml`: no role chaining; the deploy role is re-assumed before long steps;
  - `ci.yml` and `drift.yml`: no member-role variable; platform plans need no role to assume.
- Scripts:
  - `verify-aws-foundations.py` rewritten: 16 checks for one account;
  - `verify-deploy-roles.sh`: 32 allow/deny cases per environment, including the boundary, the other environment and regions;
  - `delete-default-vpcs.py`: one account.
- `mise.toml`: `AWS_PROFILE=shipsure-readonly`.
- READMEs and runbooks updated.

**Verified**
- `tofu validate`: bootstrap, platform base, platform runtime.
- Checkov after decision 0030: the trail log group now keeps logs one year (CKV_AWS_338), and CKV_AWS_68 (WAF on CloudFront) is skipped with decision 0030 as the reason. 583 passed, 0 failed, 78 skipped. The retention change is applied by `bootstrap-apply` after the merge.
- Checkov (pinned image): 552 passed, 0 failed, 79 skipped with reasons.
- `tofu plan` against the new account with the owner's `aws login` profile: **114 to add, 0 to change, 0 to destroy**. Nothing was applied.
- `delete-default-vpcs.py` dry run: it would delete the default VPC (3 subnets, 1 internet gateway, nothing attached). Not run.

**First apply (owner ran it, 2026-12-19)**
- About 108 of the 114 resources were created, all in eu-north-1.
- The six in us-east-1 (the sign-in, IAM and Organizations alert rules and their topic) were refused: "explicit deny in a service control policy" from AWS's own organisation. A dry run confirms the account may create nothing outside eu-north-1.
- Decision 0030:
  - those alerts now come from the trail's CloudWatch Logs group (metric filters and alarms);
  - the runtime WAF moves from CloudFront to the ALB (regional);
  - the CI boundary allows eu-north-1 only.
- Follow-up plan: 11 to add, 5 to change, 0 to destroy. The drift it lists is only fields AWS filled in after the first apply (tags, attached policies).

**Second apply (owner ran it, 2026-12-19)**
- "Apply complete! Resources: 11 added, 4 changed, 0 destroyed."
- State moved to the S3 bucket (`bootstrap/terraform.tfstate`, SSE-KMS, lock file); 145 resources, same as the local state. The local state files were deleted. `tofu plan` from S3: no changes.
- GitHub secrets set for the new account: `AWS_CI_PLAN_ROLE_ARN`, `BOOTSTRAP_TFVARS`, `BOOTSTRAP_BACKEND_HCL`, `PLATFORM_<ENV>_BASE_TFVARS` and `_BACKEND_HCL`; `AWS_CI_APPLY_ROLE_ARN` (`aws-bootstrap`); per environment `AWS_CI_DEPLOY_ROLE_ARN`, `RUNTIME_TFVARS`, `RUNTIME_BACKEND_HCL`, `IMAGE_REGISTRY`. `AWS_ACCOUNT_DEPLOY_ROLE_ARN` deleted. Images stay in dev's registry; staging pulls them in the same account through its roles' own policies, so the repository policy is gone (`image_pull_account_ids = []`).
- Repository variable `AWS_ACCOUNT_READY=true`.
- `shipsure-readonly` profile added locally (role chaining limits it to 1-hour sessions).
- `mise run verify-aws`: 12 pass, 3 wait, 1 fail. The fail is root MFA (owner). Waits: 3 Config rules not yet evaluated, the alert subscription not yet confirmed, the default VPC.
- `mise run verify-deploy-roles`: 64 of 64 cases as expected (32 each for dev and staging).

**Waiting for the owner**
- Approve deleting the default VPC.
- Turn on root MFA (Config rule `shipsure-root-mfa`; `get-account-summary` shows `AccountMFAEnabled: 0`).
- Confirm the alert subscription email.
- Review and merge this pull request.

**Next**
1. After the merge: `platform-base` applies the dev and staging base layers from CI; re-enable `reaper` and `drift` (not before: `main` still holds the organisation code until this merges).
2. The staging deploy run (checks whether CloudFront can be created on the Free plan).
3. Update TM-010 and TM-020 after a successful run.
