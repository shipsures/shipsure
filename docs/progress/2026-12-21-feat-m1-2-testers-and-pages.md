# 2026-12-21 · feat/m1-2-testers-and-pages (M1.2, second of two pull requests)

## Done

- **Platform admins** (decision 0037, Proposed):
  - `Permission::Admin`: the Cognito group `admins` plus an authenticator app, checked through the new `Directory` interface (`crates/providers`) and its Cognito implementation (`crates/providers/aws/src/cognito.rs`);
  - an admin without an app gets 403; a Cognito outage gives 503.
- **`POST /v1/admin/testers`:**
  - creates a tester account; Cognito emails the invitation;
  - each call is recorded in the new `platform_audit_events` table (migration 0006; insert-only, row-level security on).
- **Infrastructure:**
  - `admins` group and `admin-setup` client in platform-base;
  - API task role: three Cognito admin actions on its own pool;
  - runtime boundary: the same three actions on pools tagged with the environment (bootstrap layer).
- **Owner tooling:** `scripts/admin-mfa.sh` and `docs/runbooks/platform-admins.md`, for becoming an admin with an authenticator app.
- **Web pages**, in Swedish and English:
  - home: workspaces and create;
  - `/workspaces/[id]`: members, invite, role change and remove;
  - `/invite`: the token stays in the fragment and session storage, never in a URL a server sees;
  - `/admin`: invite a tester.

  The server actions pass the browser's own `Origin` header to the API's CSRF check.
- **Browser test** `e2e/workspaces.spec.ts` (Swedish) covers:
  - tester 1 creates a workspace and invites tester 2;
  - tester 2 is refused before accepting, then joins as editor and sees no owner controls;
  - the link fails the second time;
  - no sign-up link.

  `scripts/e2e-user.sh` creates both testers and fails if the pool allows self sign-up.

## Tests run locally

- `mise run lint`: passed.
- `cargo test --workspace --all-features`: 98 passed, 0 failed. This includes the admin tests: no-MFA admin refused, non-admin refused, audit rows, app role cannot read the platform audit log, and an outage gives 503.
- Web: vitest 30 passed, 97.6% lines; `next build` passed.
- **Not run locally:** the Playwright test, which needs staging. It runs in the deploy after merge.

## Owner steps after merge

1. Check that `bootstrap-apply` and `platform-base` ran: the boundary, the `admins` group and the `admin-setup` client.
2. Become an admin: `docs/runbooks/platform-admins.md`.

## Next

- M1.3 (templates and the `local` SDK), which can run in parallel.
- M1.4 (stack recommendation at project creation).
