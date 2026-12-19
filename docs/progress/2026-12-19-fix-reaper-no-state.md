# Reaper: an environment that was never deployed is not running

**What happened**
- The scheduled `reaper` run 50548500210 (2026-12-19 22:33) failed for dev with "No state file was found". Dev had never been deployed in the new account, so its runtime state file did not exist. `tofu state list` exits with an error in that case, and the step stopped.
- Once an environment has been deployed and destroyed, an empty state file remains and the reaper works. So the failure only hits environments that were never deployed.

**Fix**
- `scripts/runtime-state-list.sh` lists the runtime resources. A missing state file counts as not running. Any other error, such as access denied or a broken backend, still fails, with account ids masked. Fail-closed is unchanged.
- `reaper.yml` and `scripts/runtime-destroy.sh` use it.

**Verified**
- Locally with an empty configuration (no state): no output, exit 0. A stand-in `tofu` that fails with another error: exit 1, with the id masked. A stand-in that lists resources: they are printed.
- `bash -n` on both scripts; zizmor: no findings.

**Also seen**
- Staging run 50547513138, the first started by a merge (#37), passed its deploy job, so the M0.8 item "a merge to main reaches staging with no manual step" is proven.
- The schedule ran only twice since `reaper` was re-enabled (GitHub delays and drops scheduled runs when load is high). The deploy's own destroy job remains the main clean-up; the reaper is the safety net.
