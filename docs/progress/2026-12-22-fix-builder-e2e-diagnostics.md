# 2026-12-22 — fix/builder-e2e-diagnostics

## Done

- Staging run 51174595919 (after PR #72, M1.7):
  - passed: GitHub check, sandbox probe, smoke test, sign-in, workspaces, both preview kinds, destroy;
  - **failed: the new builder test.** After "Appen är igång." the preview frame showed the preview proxy's own page (title "Förhandsvisning") for the whole 5 minutes, so the template app never appeared.
  - Sandbox start times, the first ones recorded: 91, 55 and 63 seconds from start request to running.
- The cause is not known yet. The proxy page is either "not signed in" (401) or "starting or stopped" (503). The test did not say which, and the proxy's and sandbox's logs were destroyed with the environment.
  - A local check showed that Playwright's Chromium (1.66.1) keeps and sends a `SameSite=None; Partitioned` cookie set through a redirect in a sandboxed, cross-site frame inserted by script. So the cookie change in 0043 is the less likely cause.
- This pull request adds diagnostics:
  - the builder test's preview check reports, on failure, the frame's text and the status and path of the last navigations (never the query: an entry link carries a token);
  - a deploy step, only after failed browser tests, prints the time, level, message, session id and seconds from the sandbox, preview-proxy and worker logs (`scripts/runtime-failure-logs.sh`). Other fields are dropped, so request paths with tokens never reach the public log.

## Next

- Merge; the staging run then shows which page the frame got, and the logs show whether the sandbox reported "preview ready" and whether the proxy logged "preview opened".
- Fix the cause in a follow-up and rerun. M1.7 acceptance waits for a green builder test.

## Blocked

- Nothing.
