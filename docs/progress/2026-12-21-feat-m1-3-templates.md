# 2026-12-21 · feat/m1-3-templates (M1.3 and M1.4)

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

- **`templates/frontend-react-static`** (Vite) and **`templates/frontend-nextjs`** (server rendering, `Dockerfile`, session module, runtime `/api` forwarding):
  - Swedish and English pages for sign-up, email confirmation, sign-in and password reset;
  - React: 6 tests; Next.js: 12 tests.
- **Both combinations run end to end** in CI (`scripts/template-smoke.sh`); both passed locally.
- **SDK fix:** the outbox writer now flushes. Tokio finishes file writes in the background, so a reader could miss the newest line. That caused the template test failure seen in CI on PR #61.
- **Owner feedback (2026-12-21):** fewer, larger pull requests. M1.4 joins this pull request.

- **M1.4, stack recommendation** (decision 0039):
  - `templates/stack-rubric.yaml` v1, checked by `crates/domain/src/stack.rs`; every possible set of answers is tested;
  - API: `GET /v1/stack/rubric`, `POST /v1/stack/recommendation`, and `GET/POST /v1/workspaces/{id}/projects`;
  - the project form on the workspace page;
  - `project.created` records the answers, recommended and chosen option, rubric version and template commit (`SHIPSURE_COMMIT` from the deploy);
  - the Swedish browser test creates a project.

## Tests run locally (whole pull request)

- `cargo test --workspace --all-features`: 105 passed, 0 failed. This includes `projects_are_created_from_the_recommendation_and_audited`; the cross-tenant and role checks now cover the two project routes.
- Web: 32 passed (97.8% lines); `next build` passed.
- Templates: SDK 13 passed, backend 12 passed, React 6 passed, Next.js 12 passed; both combinations passed end to end.
- **Not run locally:** the Playwright test, which needs staging. It runs in the deploy after merge.

## Notes

- Port 8080 on the build machine belongs to another project. Local template runs use 18080.
- Point `CARGO_TARGET_DIR` at the platform's `target/` for template builds, so the disk does not fill up with extra copies.
