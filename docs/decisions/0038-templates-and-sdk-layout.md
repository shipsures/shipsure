# 0038. Template and SDK layout, and the template auth module (M1.3)

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends: `docs/phases/phase-1-plan.md` M1.3

## Context

M1.3 adds the app templates and the `local` platform SDK (plan section 7, decision 0005). The plan leaves several choices open:
- how the templates sit in this repository;
- how an app depends on the SDK;
- how the pre-built `auth` module works.

## Decision

1. **Own workspaces.**
   - `packages/sdk-rust` and `templates/backend-rust-actix/backend` are separate Cargo workspaces, each with its own lockfile, as they will be in a customer's repository. The platform workspace does not include them.
   - CI checks them in the `templates` job:
     - formatting and Clippy with warnings denied;
     - cargo-deny with the repository's `deny.toml`;
     - cargo-audit of each lockfile;
     - tests against PostgreSQL;
     - starting the backend and calling `/healthz`.
   - The job runs on every pull request, which covers the plan's "every change under `templates/` or `packages/`".
2. **SDK dependency.**
   - Inside this repository the template depends on the SDK by path.
   - When M1.5 creates an app repository from the template, it rewrites that line to a git dependency on `shipsures/shipsure`, pinned to the commit the template came from. Each project records that commit (TM-053).
   - The template `Dockerfile` is written for the app repository, where the SDK comes from git.
3. **The SDK's `local` back end** covers:
   - storage in folders, with HMAC-signed, expiring download links;
   - an in-memory queue with visibility timeouts;
   - email and SMS written to an outbox file instead of being sent; SMS goes only to opted-in numbers;
   - secrets from environment variables or files, never printed.

   `PLATFORM_PROVIDER=aws` or `azure` is refused at start-up until those back ends exist (Phase 2 and Phase 6). It is not a silent fallback.
4. **Template SQL is checked at run time.**
   - The template uses `sqlx::query(...).bind(...)`, not the compile-time `query!` macros that the platform uses. An app then builds without a database or a query cache, both in the sandbox and on a customer's laptop.
   - Every query has bound parameters, and the tests run every query against PostgreSQL.
5. **The `auth` module:**
   - **Passwords:** Argon2id, at least 12 characters, at most 1024 bytes.
   - **Sign-up:**
     - every valid request gets 202;
     - a new address gets a verification link (24 hours, single use);
     - a taken address gets a notice email instead, so answers never reveal whether an account exists;
     - sign-in with an unknown address costs the same as with a wrong password (a decoy hash).
   - **Password reset:**
     - a link valid for one hour, single use;
     - setting the new password ends every session and voids other reset links;
     - following the link also counts as verifying the address.
   - **Sessions:**
     - kept on the server, with only hashes stored;
     - the cookie is `__Host-session`, Secure, HttpOnly, SameSite=Lax;
     - a session ends after 14 days, or after 7 days without use.

     The cookie header is built by hand. The cookie library bundled with actix-web has a known advisory (RUSTSEC-2026-0594, the same reason as in decision 0027).
   - **CSRF:** every request except GET, HEAD and OPTIONS needs `Origin` equal to `APP_ORIGIN`.
   - **Attempt limits:** 10 attempts per address and action every 15 minutes, counted in memory.
   - **Roles:** `member` and `admin`. Only admins change roles, through `CurrentUser::require`.
   - Email links carry the token in the fragment (`/verify-email#…`, `/reset-password#…`), so no server log sees it.
6. **The frontend templates.**
   - `frontend-react-static` is a Vite build to static files.
   - `frontend-nextjs` renders on the server. It has:
     - its own `Dockerfile`;
     - the pre-built session module `lib/session.ts`;
     - `/api` forwarded to `BACKEND_URL` by a route handler that reads the address when the server runs, so one image works in every environment.
   - Each frontend calls only the app's backend under `/api` on its own origin, and the backend's origin check applies.
   - Both have Swedish and English pages for:
     - sign-up;
     - email confirmation (the token stays in the link's fragment);
     - sign-in;
     - password reset.
   - CI runs each backend and frontend combination end to end with `scripts/template-smoke.sh`. It covers:
     - the start page;
     - sign-up;
     - the emailed link from the local outbox;
     - sign-in and "who am I";
     - refusal of a change without the right origin.
7. **One pull request for M1.3 and M1.4** (the owner, 2026-12-21: fewer, larger pull requests).

## Consequences

- An app's queries are not checked at compile time. Tests carry that weight, and the gate runs them on every change.
- In-memory attempt limits apply per instance, like the platform's (decision 0036).
- Template upgrades reach existing apps only through a change request (plan section 7).
