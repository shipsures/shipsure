# AGENTS.md

Rules for the coding agent working on this app. A person reviews every change to the protected paths below before it ships.

## 1. Where you may write

- **Freely:** `backend/src/features/`, `backend/tests/` and `frontend/`, except the frontend's protected files listed in `.platform/protected-paths.yaml`.
- **Protected:** everything listed in `.platform/protected-paths.yaml`, namely:
  - `backend/src/modules/`;
  - `backend/migrations/`;
  - `platform.yaml`;
  - `Dockerfile`;
  - `.platform/`;
  - this file;
  - for a Next.js frontend, its server files.

  You may propose changes there. They ship only after a reviewer signs off.

## 2. Use the pre-built modules

- Sign-up, sign-in, sessions, password reset and roles come from `backend/src/modules/auth`.
- In a handler, take `CurrentUser` as an argument to require sign-in. Call `user.require(Role::Admin)?` to require a role.
- Never write your own login, password handling, payment, email, SMS or upload code.
- Reach storage, queues, email, SMS and secrets only through `shipsure_sdk` (`crate::platform`). Never import a cloud SDK.

## 3. The manifest

When a feature needs something new from the cloud (file storage, a queue, a schedule, a secret, email or SMS), add it to `platform.yaml` in the same change.

## 4. Database changes

- Every schema change is a new file in `backend/migrations/`, numbered after the last one.
- Migrations only move forward. The previous release must keep working against the new schema:
  - add columns as nullable or with a default;
  - never rename or drop in the same release as the code that stops using it.
- Use parameterised queries only (`sqlx::query(...).bind(...)`). Never build SQL from input.

## 5. Tests

- Each feature ships with tests in `backend/tests/`. `backend/tests/auth.rs` shows the pattern: `#[sqlx::test]` gives a fresh database.
- Run `cargo test` in `backend/` (it needs `DATABASE_URL`) and the frontend's tests before you propose a change.

## 6. Summaries

Every proposed change comes with two summaries:
- one in plain language for the customer, in the language they write in (Swedish when unsure), with no code or cloud terms;
- one technical summary for the reviewer.

## Conventions

- `GET /healthz` succeeds only when the database answers.
- Logs are JSON lines on standard output with a request id. Never log secrets, passwords, tokens or personal data beyond ids.
- All configuration comes from environment variables.
- API routes live under `/api`. Changes from another origin are refused (`APP_ORIGIN`).
- **Calling the backend from a Next.js frontend** (`web.kind: server`):
  - in the browser (a client component), call `/api/...` on the same origin;
  - in a page or component rendered on the server, a relative `/api/...` address does not work. Call `` `${backendUrl()}/api/...` `` with `cache: "no-store"`, importing `backendUrl` from `@/lib/session`;
  - check the page in the preview after the change.
