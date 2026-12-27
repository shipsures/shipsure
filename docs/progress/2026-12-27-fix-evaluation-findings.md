# 2026-12-27 — fix/evaluation-findings

The owner asked for a review of staging's logs and performance, then for every improvement it found ("continue and fix all of them").

## What the review found

Six hours of staging logs, the load balancer and ECS metrics, December's costs and the two evaluation runs:

- **Healthy:**
  - 1,712 requests: 0 server errors, 50 ms on average, 1 s at most;
  - every service at the smallest Fargate size, at most 23% CPU and 14% memory;
  - the model: USD 0.24 for 82 calls.
- **Costs:**
  - December's usage is USD 28.94 against the USD 15 budget; the credits pay it;
  - AWS Config was USD 18.47 of it.
- **Sandbox start:** about 135 seconds to the preview, of which 122 went to the first backend build.
- **The Next.js preview never refreshed by itself:** the development server refused live updates from the preview address (`allowedDevOrigins`).
- **Log noise:**
  - 40 warnings from apps' backends logging every "not signed in" answer;
  - 23 worker warnings per deploy, from before the migration;
  - 27 API warnings for a preview that was still starting (409).
- **The agent stopped after announcing work:** fixed in #88.

## Changed

- **AWS Config (decision 0049, owner-approved):**
  - 16 more resource types are not recorded, all of them created only by temporary environments and read by no Config rule;
  - IAM, security groups, S3, KMS, secrets, databases, CloudTrail, CloudFront, WAF, load balancers and VPCs are still recorded;
  - it applies through `bootstrap-apply`, which needs the owner's approval;
  - 0042 amended, threat model D2 updated.
- **Sandbox build:**
  - the image and the sessions build the backend with line tables only, not full debug info (`CARGO_PROFILE_DEV_DEBUG`, `CARGO_PROFILE_TEST_DEBUG`), so they compile and link faster;
  - `backend built` now logs how many crates were compiled and the first eight (`compiled`, `compiled_crates`; runbook `sandboxes.md`). The cause of the 122 seconds is not known yet: these fields will show whether the image's cache matches.
- **Next.js preview:**
  - the template's `next.config.ts` allows the preview address (`PREVIEW_DEV_HOST`, set only by the sandbox) for the development server's live updates;
  - builds ignore it.
- **Request logs** (new `shipsure-telemetry::requests::RequestLog`, used by the API, the model proxy and the preview proxy):
  - a 5xx is an error;
  - 401, 403 and 429 are warnings;
  - other 4xx are information;
  - the template's backend has its own copy, where a 401 is information too (a visitor who is not signed in);
  - `tracing-actix-web`'s own error event is off (`default-features = false`).
- **Worker:**
  - the relay, the consumer and the reaper wait until the database answers before they start;
  - one `waiting for the database` line at info, and a warning only after five minutes.

## Checked

- Clippy with warnings denied: telemetry, worker, API and the template backend.
- Tests: telemetry, and the template's `request_log` test.
- Next.js template: `tsc` and 12 tests.
- `tofu fmt`; `check-docs`; `sh -n` on `start.sh`; the build-output parsing, against sample cargo messages.
- **Not run here:**
  - the model proxy and preview proxy crates (the disk is full; CI builds them);
  - the sandbox image (local Docker is broken);
  - the Config change, which applies only through `bootstrap-apply`.
- **The next deploy measures:**
  - the sandbox start time and the `compiled` count;
  - the warning counts;
  - Config's daily cost.

## Next

- Read `compiled_crates` in the next deploy. If the cache does not match, fix the image's cache.
- Owner: approve the `bootstrap-apply` run for decision 0049.
