# Runbook: database restore drill

- Milestone: M0.8, acceptance item "A restore from an RDS backup has been run once in dev". A backup counts only after a restore from it has been run (`AGENTS.md` §7, Data).
- Workflow: `.github/workflows/restore-drill.yml`. Script: `scripts/runtime-restore-drill.sh`. Check: `shipsure-worker restore-check` (`crates/db`, `restore_report`).
- Cost: one small database instance for about half an hour, a few cents. The budget brake (`shipsure-budget-brake`) refuses the restore once the monthly budget is spent.

## What it proves

1. The database's automated backups can be restored to a point in time, as a new instance, in the environment's own network.
2. The copy is complete: every migration this build ships is recorded as applied, and the copy holds the message that the deploy's queue round trip handled before the restore point.
3. Nothing is left behind: the copy is deleted at the end, even when a step failed.

## Run it

0. **Only one environment may be running.** The Free plan refuses a third database instance (seen 2026-12-19: `InstanceQuotaExceeded` with dev and staging running). The drill checks this first and stops with an explanation. Wait until no staging run is in progress: `gh run list -R shipsures/shipsure --workflow deploy`.
1. Start the environment and keep it running:
   ```bash
   gh workflow run deploy -R shipsures/shipsure -f environment=dev -f keep_hours=1
   ```
   Wait until the deploy job has passed (about 25 minutes). The queue round trip writes the data the drill looks for.
2. Start the drill straight away, so the environment is still running for its whole duration:
   ```bash
   gh workflow run restore-drill -R shipsures/shipsure -f environment=dev
   ```
3. The run summary shows the latest restorable time, how long the restore took, the check's counts and "restored copy deleted". It takes 25–45 minutes:
   - up to 20 minutes for the automated backups to reach the start of the drill;
   - 10–20 minutes for the restore;
   - about 5 minutes to delete the copy.

Runs share the concurrency group `runtime-<env>` with `deploy`, so a drill never overlaps a deploy or destroy of the same environment.

## When it fails

| Step | What to look at |
| --- | --- |
| Read the running environment | The runtime layer is not running. Deploy with `keep_hours` 1 or more first |
| Restore to a point in time | "another database is running": the other environment is up. Run again once it is destroyed. "did not reach the start of the drill": RDS has not caught up with its backups. Run the drill again. "already exists": a copy from an earlier run is left. The delete step of any run removes it, or delete `shipsure-<env>-restore-drill` by hand |
| Check the restored copy | The task log lines printed in the step: how many migrations were expected and found, and how many handled messages |
| Delete the restored copy | Delete `shipsure-<env>-restore-drill` in the RDS console. It is not in any OpenTofu state, so the reaper does not remove it. While it exists, the reaper cannot delete the environment's database subnet group |

## Record

Write the date, the run id and the restore time in the progress note of the change that ran it. The first run closes the M0.8 acceptance item.
