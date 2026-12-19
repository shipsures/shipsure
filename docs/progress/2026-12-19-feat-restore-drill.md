# M0.8: database restore drill

**Done**
- `crates/db`: `restore_report` reads, from a database, how many migrations are applied (against the number this build ships) and how many messages the worker handled. `RestoreReport::verdict` refuses a copy that misses a migration or holds no handled message.
- `shipsure-worker restore-check`: a one-off task that runs that check and exits non-zero on failure.
- `scripts/runtime-restore-drill.sh`, in three steps:
  - `restore`: waits until the automated backups reach the start of the drill, then restores `shipsure-<env>-restore-drill` to the latest restorable time, with the source's subnet group, security group, parameter group, CA and instance class, tagged for the environment;
  - `check`: runs `restore-check` as the migration task, with `DB_HOST` pointing at the copy;
  - `delete`: deletes the copy.
- `.github/workflows/restore-drill.yml`: started by hand from `main`. Runs in the environment's GitHub environment with its deploy role, renews the credentials between steps, and always deletes the copy. It shares the concurrency group `runtime-<env>` with `deploy`.
- `docs/runbooks/restore-drill.md`, and the runbook index (which also no longer describes the closed organisation).
- **Budget brake gap closed:** `shipsure-budget-brake` refused new and snapshot-restored databases, but not point-in-time restores. It now also denies `rds:RestoreDBInstanceToPointInTime`, `RestoreDBInstanceFromS3`, `RestoreDBClusterToPointInTime` and `RestoreDBClusterFromSnapshot`. `bootstrap-apply` applies this after the merge (owner approval).

**Verified**
- `cargo test -p shipsure-db --test postgres`: 9 passed. The new test covers an empty copy (refused), a complete copy (accepted) and a copy missing a migration (refused).
- `cargo clippy` (db, worker, all targets, warnings denied); `cargo fmt`; SQLx query cache regenerated.
- zizmor: no findings. `bash -n` on the script. shellcheck is not installed locally.

**Next**
1. After the merge: approve `bootstrap-apply` (brake), then run dev with `keep_hours=1` and the drill. Record the result; it closes the last open M0.8 acceptance item.
2. M0.9 observability baseline.
