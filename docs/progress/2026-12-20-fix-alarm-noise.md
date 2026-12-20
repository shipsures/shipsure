# Alarms: fewer emails from temporary environments

**What happened**
- The first staging run with alarms (from #43) created 13 alarms. The owner received about 13 emails:
  - about 10 "OK" emails, one per alarm on its first data;
  - 3 "ALARM" emails from `*-not-running`. The alarms were created before the ECS services, and missing data counts as breaching.
- Every merge starts a staging run, so that would repeat on every merge.

**Fix** (`infra/modules/platform-runtime/observability.tf`)
- No `ok_actions`: an alarm emails only when it fires.
- Alarms depend on the ECS services: they are created after them and destroyed before them.
- Evaluation periods per alarm (`datapoints_to_alarm` equal):
  - `not-running`: 3 × 5 minutes;
  - `unhealthy`: 10 × 1 minute, because the deploy's rollback drill makes a target unhealthy for about 5 minutes on purpose;
  - the others: 1.
- The runbook, the drill script and decision 0031 (amendment, item 5) say so. The drill's owner check is now the one "ALARM" email.

**Verified**
- `tofu validate` and `tofu fmt`; `bash -n`.
- The next staging run shows whether starting and destroying an environment sends any email.
