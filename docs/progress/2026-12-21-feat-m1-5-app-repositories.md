# 2026-12-21 · feat/m1-5-app-repositories (M1.5)

## Done

- **The owner** created the `shipsures-apps` organisation (free plan) and the App `shipsure-platform` (app id 6330462, installation 195713174), with the planned permissions and the webhook inactive.
- **Decision 0040** (Proposed): public app repositories while only testers build; rulesets; scoped tokens; signed webhooks.
- **`crates/github`** handles:
  - the App JWT;
  - installation tokens per job (`sandbox`, `setup`, `create_repositories`);
  - creating a repository, committing the composed templates and applying the rulesets (no bypass actors; `main` changes only through a pull request; no force-push or deletion on `main` or `work/**`);
  - `try_push` for the checks;
  - webhook HMAC verification.

  The PEM markers are built from parts, for secret scanning.
- **Worker:**
  - `templates.rs` composes an app repository: the backend at the root, the chosen frontend in `frontend/`, the manifest's `app` and `web.kind` set, and the SDK pinned to the platform commit;
  - `repositories.rs` creates, fills and protects the repository and marks the project `ready`; every step is safe to repeat;
  - `github-check` runs the deploy's check against the real organisation;
  - the handler is now async.
- **Database:** migration 0007 adds `projects.repository_status` and `github_deliveries`. Project creation queues `project.repository` in the same transaction.
- **API:** `POST /v1/webhooks/github` (public, signed).
- **Infrastructure:**
  - the base layer holds the secrets `github-app` and `github-webhook` (values stored by the owner);
  - only the worker role may read the App key, and only the API role the webhook secret;
  - the `github-check` task definition;
  - the templates are copied into the worker image;
  - the deploy role may run IAM's simulator on its runtime roles;
  - the deploy has a "GitHub App check" step.
- **Docs:** runbook `docs/runbooks/github-app.md`; TM-014, TM-048 and TM-051 updated; plan 09 and the M1.5 plan amended.

## Tests run locally

- `cargo test --workspace --all-features`: 121 passed, 0 failed. New tests:
  - the GitHub crate (9): JWT, scopes, rulesets, the call sequence against a stand-in GitHub, and webhook signatures;
  - the worker: template composition (4) and the repository job end to end with a stand-in GitHub and PostgreSQL (without a key it stays queued; repeating it changes nothing);
  - the API: webhook signatures, replay and fail-closed.
- **Not run locally:** the real-organisation check. It runs in the deploy after the owner stores the App key.

## Owner steps after merge

1. Store the App key: `docs/runbooks/github-app.md`, "Store the App key". Do it right after the merge: the deploy's GitHub step needs it, and fails with a clear message otherwise. Rerun the deploy after storing it.
2. Approve the `bootstrap-apply` run, which lets the deploy role use IAM's simulator.

## Next

- M1.6: the sandbox on Fargate, the egress allow-list and the authenticated preview.

## Notes

- The build machine's disk is small. Set `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` for local builds (about 1.3 GB instead of 8 GB).
