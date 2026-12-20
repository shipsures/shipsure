# M0.9 step 3: the alarm drill (acceptance test)

**Done**
- `shipsure-worker alarm-check` logs exactly one `ERROR` line (with `drill: true`) and exits, touching nothing else.
- `scripts/runtime-alarm-drill.sh` and `.github/workflows/alarm-drill.yml` (manual, from `main`, the environment's deploy role, the `runtime-<env>` concurrency group):
  - the alarm must start in `OK`;
  - run `alarm-check` with the **worker's** task definition, so the line lands in the worker's log group, where the metric filter is;
  - wait for `shipsure-<env>-worker-errors` to reach `ALARM`;
  - check that the alarm's runbook link answers 200 and has the named section;
  - wait for `OK`.
- `docs/runbooks/alarms.md`: an "Alarm drill" section.

**Verified**
- `apps/worker/tests/alarm_check.rs`: the real binary prints exactly one JSON line with `"level": "ERROR"` and `drill: true`. That is the field the metric filter `{ $.level = "ERROR" }` reads.
- Clippy (warnings denied), rustfmt, zizmor, `bash -n`. The runbook check was run against the live page: it answers 200 and the `## error-log-lines` section is found.

**Next**
1. After the merge, with `bootstrap-apply` approved and the `shipsure-ops-alerts` email confirmed: dev with `keep_hours=1`, then `alarm-drill`, then the restore drill (both while staging is down). The owner confirms the alarm emails. This closes M0.9's acceptance test and M0.8's restore item.
2. Web (Next.js) traces and structured logs.
