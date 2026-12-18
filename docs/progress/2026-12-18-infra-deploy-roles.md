# M0.8 step 6: deploy roles for dev and staging

**Done**
- `infra/bootstrap/ci_deploy.tf`: `shipsure-ci-deploy-<env>` in the management account for `dev` and `staging`. GitHub OIDC, trusted only from the GitHub environment of the same name. It can read and write only `platform/<env>/*` state and assume one role in that environment's account.
- `infra/modules/deploy-role`: `shipsure-ci-deploy` in cp-dev and cp-staging, plus the permissions boundary `shipsure-runtime-boundary`.
  - It manages the services the platform layers use (VPC endpoints, NAT, load balancer, ECS, ECR, RDS, logs, CloudFront, WAF, Cognito, SQS, KMS, Secrets Manager, this environment's buckets).
  - It creates IAM roles only under `/shipsure-runtime/` and only with the boundary attached, and passes them only to ECS tasks.
  - Denied: reading secret values, changing itself, the boundary, the plan role or the bootstrap network, starting EC2 instances, VPNs, key pairs, ECS exec.
  - The boundary allows images, this environment's log groups (`/shipsure/<env>/*`), `Shipsure/*` metrics, traces, and this environment's secrets, keys, queues and bucket.

**Verified**
- `tofu validate`; read-only plan (no lock): **10 to add, 0 to change, 0 to destroy**, all IAM, no cost.
- Checkov: 458 passed, 0 failed.

**Next**
- Owner approves the `bootstrap-apply` run after merge.
- Then: GitHub environments `dev` and `staging` with `AWS_CI_DEPLOY_ROLE_ARN`, and the platform `base` layer (first small spend: one KMS key, about USD 1 per month per environment).
- After the first apply: IAM policy simulation tests (for example, creating a role without the boundary is denied).
