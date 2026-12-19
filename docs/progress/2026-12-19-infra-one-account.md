# M0.5 again: foundations for the one account (decision 0029)

**Done**
- `infra/bootstrap` rewritten for one account, with no organisation, service control policies, GuardDuty, Security Hub or Access Analyzer:
  - state bucket; one KMS key for the state and the logs;
  - account trail (multi-Region, validated, KMS) into a log bucket that only `shipsure-ci-bootstrap-apply` and the owner's role may delete from or unprotect;
  - AWS Config with 9 managed rules: root MFA, no root key, S3 public access block, RDS encrypted and not public, trail multi-Region and validated, EBS default encryption, no open SSH;
  - security alerts by email: root sign-in, sign-in without MFA, IAM changes outside CI, any Organizations or Control Tower write (us-east-1); trail or Config stopped, security group opened to the world, KMS key deletion outside CI (eu-north-1);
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
  - `verify-aws-foundations.py` rewritten: 15 checks for one account;
  - `verify-deploy-roles.sh`: 31 allow/deny cases, including the boundary, the other environment and regions;
  - `delete-default-vpcs.py`: one account.
- `mise.toml`: `AWS_PROFILE=shipsure-readonly`.
- READMEs and runbooks updated.

**Verified**
- `tofu validate`: bootstrap, platform base, platform runtime.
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

**Waiting for the owner**
- Apply the follow-up plan (decision 0030).
- Approve deleting the default VPC.
- Turn on root MFA (Config rule `shipsure-root-mfa`; `get-account-summary` shows `AccountMFAEnabled: 0`).

**Next**
1. After the apply:
   - confirm both alert emails;
   - move the state to S3;
   - set the GitHub secrets (`AWS_CI_PLAN_ROLE_ARN`, `AWS_CI_APPLY_ROLE_ARN`, `BOOTSTRAP_TFVARS`, `BOOTSTRAP_BACKEND_HCL`; per environment `AWS_CI_DEPLOY_ROLE_ARN`, `RUNTIME_TFVARS`, `RUNTIME_BACKEND_HCL`, `IMAGE_REGISTRY`);
   - remove `AWS_ACCOUNT_DEPLOY_ROLE_ARN`;
   - set `AWS_ACCOUNT_READY=true`;
   - re-enable `reaper` and `drift`.
2. `mise run verify-aws` and `mise run verify-deploy-roles`.
3. The base layers for dev and staging, then the staging deploy run.
