# Sign-out, second cause: `Origin: null` under `Referrer-Policy: no-referrer`

**Staging run 5 (50535586699, 2026-12-19)**
- Same result as run 4: everything passed up to sign-in, sign-out timed out, and the rollback drill was skipped. `destroy` ran.
- The staging API log showed the real cause: `POST /v1/auth/logout` answered **403 Forbidden** twice. That is the API's same-origin (CSRF) check, so the request never got as far as the redirect that #34 fixed.

**Cause**
- The web app sent `Referrer-Policy: no-referrer`. Under the Fetch standard, a form POST from such a page carries `Origin: null`, not the page's origin, so `same_origin()` refuses it.
- Proven locally in Playwright's Chromium with a two-line page and a form POST: under `no-referrer` the server saw `Origin: null`; under `same-origin` it saw the real origin.
- #34 is still needed: once the API answers 303, the browser must be allowed to follow it to Cognito (`form-action`).

**Fix in this pull request**
- `apps/web/next.config.ts`: `Referrer-Policy: same-origin`. Other sites still get no referrer. The API's CSRF check is unchanged, as strict as before.
- `apps/web/next.config.test.ts`: fails if the policy goes back to one that strips the `Origin`.

**Verified**
- `apps/web`: lint, typecheck, 12 tests pass; Prettier.

**Next**
1. After the merge: staging run 6, with `keep_hours=1` (the owner asked to keep staging for an hour). It is kept only if every check passes.
2. Then update TM-010 and TM-020, and refresh `CURRENT_MILESTONE.md` in its own pull request.
