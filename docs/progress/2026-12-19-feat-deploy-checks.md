# M0.8 step 12: deploy checks (queue, sign-in, rollback) and first-run fix

**First deploy run (staging, run 50481888134)**
- `images`: built, scanned, pushed by digest and signed.
- `deploy`: **all three signatures verified across accounts** (staging reading the cp-dev registry; the pull permissions are enough). Apply then failed: EC2 refuses an apostrophe in a security group description ("CloudFront's"). Fixed here.
- `destroy`: "Destroy complete! Resources: 45 destroyed." The failure path cleans up as designed.

**Added**
- `shipsure-worker ping`: a one-off command that queues one `ping` through the outbox. Test `a_queued_ping_travels_outbox_to_queue_to_consumer` (real PostgreSQL).
- Deploy job, after the smoke test:
  - `scripts/runtime-ping-check.sh`: runs the ping task, then waits for the worker's `ping handled` log line with that id (outbox → SQS → consumer → processed).
  - Playwright (`apps/web/e2e/sign-in.spec.ts`, `@playwright/test` 1.66.1): signs in through Cognito's managed login with a per-run test user (`scripts/e2e-user.sh`; random password, masked; always deleted), sees "Signed in as", checks the session cookie is HttpOnly, Secure and SameSite=Lax and the only cookie, finds no JWT in `document.cookie`, local or session storage, the page HTML or any same-origin response, then signs out. Traces, screenshots and videos are off (artifacts are public).
  - `scripts/runtime-rollback-drill.sh`: registers an api revision that cannot start (invalid `DB_MAX_CONNECTIONS`), deploys it and requires the circuit breaker to return to the previous revision by itself; then the smoke test runs again.
- Runtime output `user_pool_id`.

**Verified locally**
- `cargo test -p shipsure-worker` (5 pass), clippy, `tsc`, ESLint, vitest, zizmor, `mise run lint`.

**Next**
- Merge, then rerun the deploy on staging (`keep_hours = 0`). Record results for TM-010 (Playwright) and TM-020 (rollback) once they pass in staging.
