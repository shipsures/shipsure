# 2026-12-22 · fix/sandbox-check-outputs

## Done

- **Run 51095150329** got further than any run before:
  - **the GitHub check passed again**;
  - **every service became stable**, including `egress-proxy` and `preview-proxy`, so #68's endpoint fix worked.
- **The sandbox network check then failed at once.** `aws ecs run-task` got no subnets or security groups, because the root runtime layer did not re-export the module's new `sandbox_check` output (nor `preview_url`).
- **Fix:**
  - both outputs are added to `infra/platform/runtime/outputs.tf`;
  - the script stops with a clear message if the output is missing;
  - every output the scripts and the deploy workflow read is now exported (checked with grep).

## Next

The deploy after this merge: the sandbox probe, then the browser tests with both previews.
