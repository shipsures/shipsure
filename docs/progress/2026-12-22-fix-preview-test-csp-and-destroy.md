# 2026-12-22 · fix/preview-test-csp-and-destroy

## Done

- **Run 51121327196** (after #70):
  - **the sandbox network check passed 13 of 13**, including "DNS for index.crates.io resolves" and "proxy reaches index.crates.io";
  - the smoke test and the first two browser tests passed;
  - in the preview test, a sandbox started for "E2E Butik" (static React), reached "Förhandsvisningen är igång", and **the preview opened on its own address with the title "App"**.
- **The browser test then failed on the cookie check.** Only one of the two probe requests reached the route. The template's own CSP (`connect-src 'self'`) stops the preview page's request to the builder inside the browser, before it is sent.
  - The isolation held, but the test could not observe it.
  - Fix: the check runs in a copy of the browser's state (`storageState`) with `bypassCSP`. That tests the cookie scoping alone, which must hold even if an app changes its CSP.
- **Destroy failed:** the test's sandbox task was still running, so the sandbox cluster and its security group could not be deleted.
  - The worker had already been destroyed, so the reaper could not stop that task. I stopped the leftover task by hand (`ecs stop-task`).
  - `scripts/runtime-destroy.sh` now stops every task in `shipsure-<env>-sandbox` and waits for them, before `tofu destroy`. The deploy workflow passes `ENVIRONMENT` to the step, as the reaper workflow already did.

## Next

- **Staging is partly destroyed:** the sandbox cluster and one security group remain in the runtime state. The next deploy applies over them; its destroy now stops sandboxes first.
- The deploy after this merge should cover the rest of the preview test:
  - both previews;
  - the altered-token and no-cookie checks;
  - stopping the preview;
  - `sandbox_ready_seconds`.
