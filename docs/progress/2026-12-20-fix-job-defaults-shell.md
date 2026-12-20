# pipefail really on in every job; drill results (M0.8 and M0.9)

**Correction to #40**
- #40 set `defaults.run.shell: bash` at the top of each workflow and said every step now fails when a piped command fails. **That was not true for most jobs.** A job's own `defaults.run` (which sets `working-directory`) replaces the workflow's block entirely, shell included. Restore drill run 50660483772 still logged `shell: /usr/bin/bash -e {0}`.
- Affected: 10 jobs in 8 workflows, including `deploy` (deploy, destroy), `restore-drill`, `alarm-drill`, `reaper`, `platform-base`, `bootstrap-apply`, `drift` and the plan jobs in `ci`.
- Fix: every job-level `defaults.run` now repeats `shell: bash`. A YAML check confirms every job in every workflow resolves to `bash`. This pull request's own `bootstrap-plan` job (a job-level working directory) shows `-eo pipefail` in its log.
- The results recorded since #40 were checked by reading the logs, not just the step status:
  - staging run 6: every smoke line `ok`, ping handled, rollback done;
  - the drills below: the actual values are in the logs.

**Alarm drill, M0.9 acceptance (run 50654398322, 2026-12-20, dev)**
- `shipsure-dev-worker-errors`: `OK`; the deliberate `ERROR` line was logged at 17:07:14 UTC; `ALARM` at 17:07:31; the runbook link `docs/runbooks/alarms.md#error-log-lines` resolves; `OK` again at 17:13:39.
- The owner's confirmation of the "ALARM" email is still to come.

**Restore drill, M0.8 (run 50660483772, 2026-12-20, dev)**
- Restored to the latest restorable time, 18:03:48 UTC. The copy was available after 13 minutes.
- `restore-check` read `migrations_expected: 3, migrations_applied: 3, processed_messages: 1`. The copy was deleted afterwards.
- This closes the M0.8 acceptance item "A restore from an RDS backup has been run once in dev".

**Telemetry in AWS (dev, 2026-12-20)**
- X-Ray Transaction Search is `ACTIVE`. The `aws/spans` log group holds `shipsure-api` spans named by route template (`GET /healthz`, `GET /v1/me`, `GET /v1/auth/callback`, `POST /v1/auth/logout` …), with no query values.
- Collector logs in api, worker and web: no `error` lines in 3 hours, so the trace and metric exports are accepted.
- The collector warns that the batch processor is deprecated (use exporter-level batching). That is a follow-up.
- Staging run 50649578450, the first with the collector, passed: deploy checks, rollback drill, destroy.
