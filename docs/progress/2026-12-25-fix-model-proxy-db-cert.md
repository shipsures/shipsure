# 2026-12-25 — fix/model-proxy-db-cert

## Done

- **Cause of the M1.8 staging failure** (deploy run 51778122193):
  - every sandbox stopped with "git token refused", so both preview tests and the chat test failed;
  - everything else passed: the model proxy check (prices, permissions, refusals), the sandbox network probe, smoke tests and the first two browser tests.
- **How it was found** (the logs were gone with the environment; CloudWatch metrics survive):
  - the model proxy's target group answered 2 requests, both 5xx;
  - the worker's target group received none, and the load balancer's total equalled the sum of the other target groups, so the call never reached port 8081;
  - Application Signals: the git-token route failed in 55–157 ms with one error log line each. Fast failure, not a timeout.
- **The bug:**
  - the model-proxy image copied the RDS CA bundle but did not set `DB_ROOT_CERT`, which the api and worker images do;
  - with `VerifyFull`, the database's certificate was refused, so every credential check failed as "session check failed" (503).
  - The deploy check did not see it: it sends only missing or forged credentials, which are refused before the database is read.
- **Fixes:**
  - `Dockerfile`: `ENV DB_ROOT_CERT` in the model-proxy stage.
  - `scripts/runtime-model-check.sh`: `/readyz` on the model proxy's address must answer 200, which proves the database is reached with TLS verified.
  - `scripts/runtime-failure-logs.sh`: also prints the model proxy's and the egress proxy's logs, still only time, level, message and session id.
  - The model proxy now logs the database error text with "session check failed" and "spend check failed" (CloudWatch only; the failure-log script never prints it).

## Checked

- `cargo clippy -p shipsure-model-proxy --all-targets -D warnings`, `cargo fmt`, unit tests: 11 passed.
- Not run locally: the database tests (local Docker is broken; CI runs them) and shellcheck (not installed; CI lints the scripts).

## Next

- The staging deploy after the merge is the M1.8 acceptance run. The chat test measures what one agent task costs, which the M1.9 budget estimate needs.
