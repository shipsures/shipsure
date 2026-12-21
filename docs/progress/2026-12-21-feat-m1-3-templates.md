# 2026-12-21 · feat/m1-3-templates (M1.3, first of two pull requests)

## Done

- **`packages/sdk-rust`** (`shipsure-sdk`), its own workspace. The `local` back end:
  - **storage:** keys cannot leave the area; downloads use HMAC-signed, expiring links;
  - **queue:** in memory, with visibility timeouts;
  - **email:** templated, written to an outbox, with no header injection;
  - **SMS:** opted-in numbers only; STOP is honoured;
  - **secrets:** never printed.

  `aws` and `azure` are refused until they exist. 13 tests.
- **`templates/backend-rust-actix`:**
  - `platform.yaml`, `AGENTS.md`, `README.md`, `Dockerfile` and `.platform/protected-paths.yaml`;
  - `backend/` with the pre-built `auth` module (sign-up with a verified address, sign-in, sessions, password reset, roles);
  - `/healthz` that checks the database;
  - JSON logs with request ids;
  - an origin check on changes;
  - an example feature (`/api/profile`).

  12 tests: 8 against PostgreSQL, plus unit tests.
- **CI:** a `templates` job in `ci.yml` covers formatting, Clippy, cargo-deny, cargo-audit and tests for both workspaces, and checks that the backend starts with a database and answers `/healthz`.
- **Review rules:** `CODEOWNERS` now covers `templates/` and `packages/sdk-rust/` (TM-053), and the pull request template gains a matching checkbox.
- **Decisions:** 0038 is Proposed; 0037 is marked Accepted (PR #59).

## Tests run locally

- SDK: 13 passed; Clippy clean; cargo-deny and cargo-audit clean.
- Template backend: 12 passed against `postgres:18-alpine`; Clippy clean; cargo-deny and cargo-audit clean.
- Mutation check: letting an unverified address sign in fails `sign_up_verify_sign_in_and_out`.

## Next

- M1.3, second pull request:
  - `templates/frontend-react-static` and `templates/frontend-nextjs`, with the sign-up, verify, sign-in and reset pages;
  - CI for both combinations.
- M1.4: stack rubric.
