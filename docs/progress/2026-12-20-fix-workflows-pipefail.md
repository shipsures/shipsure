# Workflows fail when a piped command fails; the restore drill and the Free plan database limit

**What happened (restore drill run 50552494581, 2026-12-19)**
- The workflow reported **success**, but the drill did not run. AWS refused the restore: "InstanceQuotaExceeded … You reached the maximum number of instances available with free plan accounts". Dev and staging both had a database running, and the copy would have been a third.
- The step still passed because it ran `script | tee -a "$GITHUB_STEP_SUMMARY"`. When no `shell` is set, GitHub runs steps with `bash -e` and **without** `pipefail`, so only `tee`'s exit status counted. The check step then failed to find the copy, and passed the same way.
- `deploy.yml` uses the same pattern for the smoke test, the queue round trip, the rollback drill and destroy. Staging run 6 (50539319460) was re-read line by line: every smoke check printed `ok`, the ping was handled, and the circuit breaker rolled back to the previous revision. Those results stand.

**Fix**
- Every workflow sets `defaults.run.shell: bash` (GitHub then runs `bash --noprofile --norc -eo pipefail`). Each existing pipeline was checked: the account-id masking greps always match valid settings (and failing on invalid settings is fail-closed), and the error-path greps are followed by `exit 1`.
- `scripts/runtime-restore-drill.sh restore` first checks that no other database instance exists, and stops with an explanation if one does. The runbook says to run the drill only while the other environment is down.

**Facts for decision 0029**
- The Free plan limits RDS to fewer instances than the account quota shows (40): a third instance was refused with two running. Dev and staging can run together; a drill copy, or a third environment, cannot.

**Verified**
- zizmor: no findings. All 7 workflows parse with `defaults.run.shell: bash`. `bash -n` on the drill script.

**Next**
1. After the merge, re-run the drill while staging is down: dev with `keep_hours=1`, then `restore-drill`. That closes M0.8.
2. M0.9 observability baseline.
