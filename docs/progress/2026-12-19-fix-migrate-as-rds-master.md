# M0.8: migrations run as the RDS master user (second staging run)

**Second deploy run (staging, run 50484529846)**
- Images signed and verified; **apply complete: 70 added** (the security group fix from #30 worked).
- The migration task exited 1. The environment was then destroyed (70 destroyed), log groups included, so the log was gone.

**Cause (reproduced locally)**
- Migration `0003_app_role.sql` ran `ALTER ROLE shipsure_app NOSUPERUSER ... NOREPLICATION NOBYPASSRLS`. Since PostgreSQL 16, only a role holding an attribute may name it in `ALTER ROLE`, even to switch it off. The RDS master user has CREATEROLE but not SUPERUSER, so RDS refuses. The tests passed because they migrated as the container's `postgres` superuser.
- New test `migrations_run_as_a_non_superuser_like_rds` migrates as a CREATEROLE, non-superuser database owner; it failed with "permission denied to alter role ... Only roles with the SUPERUSER attribute may change the SUPERUSER attribute", the same as RDS.

**Fix**
- `0003` now creates the role with the safe defaults (`NOLOGIN NOINHERIT`; PostgreSQL's defaults are NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS) and **stops the migration** if a pre-existing `shipsure_app` has any of those attributes or INHERIT (fail closed; test `migrations_refuse_an_over_privileged_app_role`).
- Editing `0003` rather than adding `0004`: it has never succeeded on any lasting database (only on test containers and the staging databases destroyed after each run), and a later migration cannot repair one that fails. A local development database that applied the old `0003` needs a reset (sqlx reports a checksum mismatch).
- `scripts/task-log.sh`: when the migration or ping task fails, the workflow log now shows the task's last 40 log lines (account ids replaced), so the cause survives the teardown.

**Verified**
- `cargo test -p shipsure-db` (8 pass, including both new tests and `app_role_is_limited`), `-p shipsure-worker`, `-p shipsure-api`: all pass.

**Next**
- Merge and run the deploy on staging again.
