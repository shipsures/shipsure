# Coverage measured in CI (AGENTS.md §6, definition of done item 2)

**Why**
- `AGENTS.md` §6 requires at least 80% coverage overall and **90%** in gate, authorisation, tenancy, sign-off and pipeline code, **measured in CI**. Nothing measured it. This was found while preparing the Phase 0 report.

**Done**
- Rust: the `rust` job runs the tests once, instrumented, with `cargo llvm-cov` (pinned 0.9.4 through mise; `llvm-tools-preview` added to the toolchain). `scripts/check-coverage.py` enforces:
  - **80%** of all workspace lines;
  - **90%** of the critical files: the API's `auth`, `signin`, `oidc`, `routes` and `lib` (middleware), `domain` `permission` and `session`, `db` `sessions`, and `crates/gate`.

  It prints a per-file table to the job summary. Phase 1 extends the critical list as the gate, tenancy and sign-off code arrives.
- Web: Vitest coverage (`@vitest/coverage-v8` 5.1.2, matching Vitest):
  - thresholds: 80% of lines overall; 90% for `lib/api.ts` (passes on only the session cookie) and `proxy.ts` (CSP);
  - scope: the server-side modules (`lib/`, `proxy.ts`, `next.config.ts`, `instrumentation.ts`). Pages and layouts are covered by the Playwright test against staging, not by unit coverage;
  - new tests: `proxy()` (the same nonce-based policy on request and response, the Cognito origin, a fresh nonce per request); `instrumentation.register()`; tracing switched on; the exporter flush fallback; the development-only `/v1` rewrite.

**Verified**
- Web: 25 tests; lines **75.9% → 98.7%**; `proxy.ts` **64.7% → 100%** (the CSP middleware itself was untested). Lint and typecheck pass.
- Rust: measured by this pull request's `rust` job; the numbers are in its summary. Not measured locally (an instrumented build needs several GB; the disk had about 0.7 GB free).
