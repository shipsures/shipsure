# M0.8 step 7: platform base layer

**Done**
- `infra/modules/platform-base` and `infra/platform/base`: the always-on layer of an environment (decision 0025).
  - One KMS key, rotated; the logs service may use it only for `/shipsure/<env>/*` log groups.
  - Job queue and dead-letter queue (5 receives), KMS-encrypted, TLS-only policy.
  - Object bucket: KMS, versioned, Block Public Access, TLS-only, test data expires after 30 days.
  - Cognito user pool: email sign-in, no self sign-up in dev and staging, 14-character passwords, optional TOTP MFA; managed login domain.
  - ECR repositories (cp-dev only) for `api`, `worker`, `web`: immutable tags, scan on push, keep 30 images; staging's account may pull.
- One configuration for both environments; state per environment and layer. Account ids only in git-ignored files.

**Verified**
- `tofu validate`. Read-only plans against the real accounts (local state, nothing applied): staging **15 to add**, dev **24 to add**, 0 to change, 0 to destroy.
- Checkov: 417 passed, 0 failed.

**Not done yet**
- Applying it: after the deploy roles (#23) are applied and the GitHub environments `dev` and `staging` exist. First spend about USD 1 per month per environment (the KMS key).
- Route 53 zones wait for the domain (decision 0026).

**Next**
- The runtime layer (`infra/platform/runtime`).
