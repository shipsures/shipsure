# Staging run 4 in the one account, and the sign-out fix

**Staging run 4 (50529804672, 2026-12-19), the first in the new account**
- The base layers were applied by `platform-base` after #33 merged: dev 21 resources, staging 15.
- Passed:
  - image signatures verified;
  - plan and apply. **CloudFront works on the Free plan**: the distribution and its VPC origin were created (open check in decisions 0029 and 0030). The regional WAF is on the ALB;
  - database migration (the fix in #31, first time on RDS);
  - stable services, smoke test, queue round trip;
  - sign-in through Cognito in the browser, with no token readable by page scripts.
- Failed: **sign-out** in the Playwright test. After "Sign out" the browser never reached `/`, so the rollback drill and the smoke test after it were skipped.
- `destroy` succeeded: nothing from the run is left running.

**Cause**
- Sign-out is a form POST to `/v1/auth/logout`. The API answers 303 to Cognito's `/logout`, which redirects to `/`.
- The web app's Content Security Policy had `form-action 'self'`. Browsers apply `form-action` to every redirect after a form is submitted, so Chrome blocked the redirect to the Cognito domain.
- The local end-to-end tests use a stand-in for Cognito on the same origin, so they could not catch it.

**Fix in this pull request**
- `apps/web/proxy.ts`: `form-action` also allows the environment's Cognito origin, read from `COGNITO_DOMAIN`. Only a bare `https` origin is accepted (no path, query, credentials or anything else); otherwise the policy stays `'self'` only. This file is a protected path and needs the owner's review.
- `infra/modules/platform-runtime/compute.tf`: the `web` container gets `COGNITO_DOMAIN` (the base layer's `cognito_domain`, the same value the API uses).
- Unit tests: the provider origin is added, and nine malformed values are refused.

**Verified**
- `pnpm lint`, `pnpm typecheck`, `pnpm test` (11 passed) in `apps/web`; Prettier; `tofu fmt`.
- Production build started locally with `COGNITO_DOMAIN` set: the response header carries `form-action 'self' https://x.auth.eu-north-1.amazoncognito.com`, so the value is read at run time, not frozen at build time.

**Next**
1. After the merge: staging run 5. Expect sign-out to pass, then the rollback drill.
2. Then update TM-010 and TM-020 and refresh `CURRENT_MILESTONE.md` (its own pull request).

**Owner items still open**
- Approve the waiting `bootstrap-apply` run (the trail log's one-year retention from #33).
- Turn on root MFA; confirm the alert subscription email.
