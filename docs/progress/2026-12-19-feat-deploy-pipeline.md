# M0.8 step 11: deploy pipeline and reaper

**Done**
- `bootstrap-apply` after #28: "Apply complete! Resources: 0 added, 2 changed, 0 destroyed." `mise run verify-deploy-roles`: 16 of 16 pass in dev and 16 of 16 in staging, including the new secret limits.
- Decision 0028 (owner's choice, 2026-12-19): images are signed with Sigstore cosign, keyless, by digest. cosign 3.1.7 pinned in `mise.toml`.
- `.github/workflows/deploy.yml` (run by hand from main):
  - `images`: build `api`, `worker`, `web` once (arm64), SBOM (kept as an artifact for 90 days), scan (fails on high), push to the cp-dev registry, take the digest from ECR, sign.
  - `deploy`: verify each signature against this workflow's identity on main, apply the runtime layer with those digests, run the `migrate` task (fails unless it exits 0), wait for stable services, run `scripts/smoke-test.sh`.
  - `destroy`: always after a failed or cancelled run; after a good run unless `keep_hours` > 0.
- `.github/workflows/reaper.yml`: twice an hour, destroys any runtime past its `expires_at` (new root output); a runtime whose expiry cannot be read counts as expired.
- `scripts/smoke-test.sh`: web health through CloudFront, home page with HSTS, nonce CSP and no framing, OpenAPI, anonymous and unknown-cookie `/v1/me` refused with problem JSON, sign-in start redirects to Cognito with PKCE (this writes a login attempt to PostgreSQL, so it proves API → database), Cognito page loads, cross-origin sign-out refused.
- GitHub environment secrets `RUNTIME_TFVARS`, `RUNTIME_BACKEND_HCL`, `AWS_ACCOUNT_DEPLOY_ROLE_ARN` and `IMAGE_REGISTRY` set for dev and staging from the git-ignored local files.
- Runbook `docs/runbooks/temporary-environments.md`; threat TM-021 updated.

**Verified**
- `tofu validate` (runtime); zizmor: no findings; `bash -n` on the new scripts.
- `scripts/runtime-settings.sh`: writes the digests and expiry; refuses settings for the wrong environment or state key and a malformed digest.
- cosign 3.1.7 against a local registry with a throwaway key: sign by digest, verify passes, an unsigned digest is refused. The bundle was stored under the `sha256-<digest>` tag (that registry has no referrers API).
- That test found a real bug before it shipped: Docker's `RepoDigests` can name a different digest from the one in the registry (containerd image store), so the workflow takes the digest from ECR.

**Not run yet**
- The workflow itself: its first run creates staging (about USD 0.21 an hour) and waits for the owner's go-ahead.
- Open question for the first run: whether ECR's referrers API needs more than the pull permissions staging has for cross-account verification. If it does, verification fails closed and the fix is a read permission in the base layer's repository policy.

**Next**
- First deploy run (owner's go-ahead), then: authenticated page test with a Cognito test user, SQS round trip through the worker, deliberate broken deploy to prove the circuit-breaker rollback, Playwright check that no token reaches browser JavaScript.
