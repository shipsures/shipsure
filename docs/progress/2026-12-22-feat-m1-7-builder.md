# 2026-12-22 · M1.7 builder (in the docs/current-milestone-m1-7 pull request)

The owner asked to put M1.7 into the open `CURRENT_MILESTONE.md` pull request (#72) rather than open another, so this pull request also edits `CURRENT_MILESTONE.md`.

## Done

- **Decision 0043** (proposed): chat with the key check, checkpoints and undo as new commits, the event stream, the preview in a frame, the seeded checkpoint. Id prefix `chk_`; plan section 16 amended; `AGENTS.md` facts and ids updated.
- **Database** (migration 0009, expand only):
  - `checkpoints`, append-only with row-level security;
  - `messages.author_id` and `messages.client_key` (idempotent sends).
- **Key detector** `shipsure_domain::secrets`: known key formats plus long high-entropy tokens. 10 tests, 5 of them property tests (proptest 1.12.0, new dev dependency).
- **API** (`apps/api/src/chat.rs`):
  - send and list messages, list checkpoints, undo, and the server-sent event stream;
  - problem types `message-too-long` and `secret-in-message`;
  - three streams per person per task; per-route limits.
  - **Tests:**
    - the route-table walk covers the new routes for roles and other workspaces;
    - a new test covers idempotency, the key refused and absent from storage and from captured logs, too-long messages, undo queued and audited, the stream's first events, the stream limit, 404 from another workspace, and 409 after the session ends.
- **Worker:**
  - `checkpoint.undo` adds a commit with the tree from before the checkpoint and moves the branch without force;
  - the `checkpoint-seed` one-off task works for `e2e-` repositories only;
  - `apps/worker/tests/checkpoints.rs` runs against a stand-in that refuses non-fast-forward updates.
- **GitHub client:** `branch_head`, `restore_before` and `change_file`.
- **Sandbox:** `start.sh` fetches the branch every 5 seconds and merges fast-forward only.
- **Preview proxy:**
  - the cookie is `SameSite=None; Partitioned`;
  - responses may be framed only by `BUILDER_ORIGIN`: the app's `X-Frame-Options` and `frame-ancestors` are replaced;
  - tests updated and added.
- **Web:**
  - the builder page `/workspaces/{id}/sessions/{session}`: status strip, chat, the preview frame, the history with undo, the public-code notice (0040);
  - an "Öppna byggaren" link on the workspace page;
  - `frame-src` limited to `PREVIEW_ORIGIN`;
  - Swedish and English messages.
- **Browser test** "a tester builds in Swedish": the preview in the frame, chat, a refused key that is not stored, a seeded checkpoint shown and undone in the preview, and axe (WCAG 2.2 AA) on the workspace and builder pages (`@axe-core/playwright` 4.14.1, new dev dependency).
- **Deploy:**
  - the browser step gets the seed script and outputs;
  - a new "Sandbox start times" step prints `sandbox_ready_seconds` before the environment is destroyed (the M1.6 carry-over).
- **Infra:** `BUILDER_ORIGIN` on the preview proxy, `PREVIEW_ORIGIN` on the web task.
- **Docs:** threat model statuses for TM-006, 011, 049, 051 and 052; runbook section "The builder"; phase plan design line; `CODEOWNERS` covers the new security files.

## Checked locally

- `cargo fmt`, Clippy with warnings denied (whole workspace), `cargo test --workspace --all-targets`: all passed.
- `cargo deny`, `cargo audit`, prettier, `tofu fmt`, the cloud-SDK check, zizmor, check-docs: passed.
- Web typecheck, ESLint and Vitest (34 tests): passed.
- Not run locally: the browser tests, which need staging; `tofu plan` (CI runs it on the pull request); osv-scanner (CI).

## Next

1. **The staging deploy after the merge:**
   - the new browser test;
   - the preview frame through CloudFront (partitioned cookie);
   - undo reaching the sandbox;
   - the printed start times.
2. **Known limits:**
   - the sandbox's token lasts under an hour, so undo reaches a sandbox only in its first hour (0043 §3). M1.8's per-session credential fixes this;
   - live reload over WebSockets is left for M1.8;
   - backend changes need a restart in the sandbox (M1.8).
3. **M1.8:** two decision notes first (agent framework, model proxy).
