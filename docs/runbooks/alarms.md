# Runbook: platform alarms

- Decision [0031](../decisions/0031-observability-baseline.md). Alarms: `infra/modules/platform-runtime/observability.tf`. Dashboard: CloudWatch → Dashboards → `shipsure-<env>`.
- Every alarm is named `shipsure-<env>-<alarm>`, links to its section below, and emails the owner through the SNS topic `shipsure-ops-alerts` when it fires. There is no email when it clears: temporary environments create fresh alarms on every run, and "OK" emails per run were noise (2026-12-20). The dashboard shows the current state.
- dev and staging are temporary (decision 0025): an alarm while an environment is being created or destroyed is often expected. Check the running `deploy`, `reaper` or drill workflow before digging in.
- Read logs with the read-only role (`AWS_PROFILE=shipsure-readonly`). Log groups: `/shipsure/<env>/<service>`. The collector sidecar logs to the same group as its service, in streams `<service>/collector/<task>`.

## server-errors

`api-5xx`, `web-5xx`, `preview-proxy-5xx` or `model-proxy-5xx`: at least 5 responses with status 5xx from the service's targets in 5 minutes.

1. Dashboard: "Server errors (5xx)" and "Recent ERROR lines".
2. Logs of the service around the time: `aws logs tail /shipsure/<env>/<service> --since 30m`.
3. If it started with a deploy, the circuit breaker should roll back by itself. If it did not, deploy the previous commit again from `main`.
4. `api` answering 503 on `/readyz` usually means it cannot reach the database: check the `shipsure-<env>` RDS instance.

## slow-responses

`api-latency` or `web-latency`: the 95th percentile response time is above 2 seconds over 5 minutes.

1. Dashboard: "Response time p95".
2. In X-Ray (CloudWatch → Traces, Transaction Search), find the slow spans for the service and route.
3. Common causes: a slow database query, Cognito token calls, or a cold service after a deploy. A short burst right after a deploy is expected.

## unhealthy-targets

`api-unhealthy` or `web-unhealthy`: the load balancer has considered a target unhealthy for 10 minutes.

1. ECS → cluster `shipsure-<env>` → service → Events: are tasks failing health checks or restarting?
2. Task logs. For `api`, `/healthz` must answer within 5 seconds.
3. The deploy's rollback drill makes a target unhealthy for about 5 minutes on purpose; the 10-minute window keeps that quiet.

## service-not-running

`<service>-not-running`: ECS reported no CPU samples for the service for 15 minutes, so no task is running.

1. ECS → service → Events and the stopped tasks' "Stopped reason": an image pull error, a missing secret, or out of memory.
2. If the environment is being destroyed (the deploy's destroy job or the reaper), this is expected.

## dead-letters

`worker-dead-letters`: a message is in `shipsure-<env>-jobs-dlq`. It failed processing more times than the queue allows.

1. Worker logs for the message id (`message_id`) and the error.
2. Look at the message (SQS → the dead-letter queue → Send and receive messages → Poll). Messages hold ids, no personal data.
3. Once the cause is fixed, move the messages back with SQS "Start DLQ redrive". Otherwise purge them, and record why in the progress note.

## queue-backlog

`worker-backlog`: the oldest message in `shipsure-<env>-jobs` has waited more than 5 minutes.

1. Is the worker running (`worker-not-running`)?
2. Worker logs: `receive failed` means it cannot reach SQS (endpoint, role or key).
3. Dashboard: "Job queue". A steadily growing backlog with a healthy worker means it is too slow. Record that, and raise it with the owner before adding tasks (cost).

## error-log-lines

`api-errors`, `worker-errors`, `egress-proxy-errors`, `preview-proxy-errors` or `model-proxy-errors`: the service, or its collector sidecar, logged at least one `ERROR` line in a minute.

1. Dashboard: "Recent ERROR lines" shows the lines, or run Logs Insights on `/shipsure/<env>/<service>`: `filter level = 'ERROR' or level = 'error'`.
2. A line from the collector (stream `<service>/collector/…`) about exporting means telemetry is not reaching X-Ray or CloudWatch: check the task role's `telemetry` policy and the `xray` and `monitoring` endpoints. The service itself keeps working.
3. **Alarm drill:** the `alarm-drill` workflow logs one `ERROR` line on purpose (`shipsure-worker alarm-check`) to prove this alarm reaches the owner (M0.9 acceptance). An alarm during a drill is expected.

## model-spend

`model-spend-80-percent`: the platform's model spend this calendar month passed 80 % of the hard cap (USD 5 to start, decision 0033). The model proxy logs the month's spend on every budget check; the alarm reads that field.

1. Dashboard: "Model calls: tokens, cost, refusals". Which sessions and workspaces spent it?
2. At 100 % the model proxy refuses every call with `model-budget-exhausted` and testers see that AI work is paused until next month. Nothing else breaks.
3. Raising the cap is the owner's decision (`model_budgets` in `infra/modules/platform-runtime/variables.tf`, then a deploy). See [`model-proxy.md`](model-proxy.md).

## model-errors

`model-bedrock-errors`: Bedrock answered the agent's model with at least 3 server errors in 5 minutes.

1. The model proxy's log: `model call failed` or `model refused the call`, with the status. Bedrock's health: the AWS Health Dashboard for Amazon Bedrock in eu-north-1.
2. The runner tells the customer the AI service is not answering; nothing is saved half-way. Calls that failed are not billed by Bedrock and the proxy records nothing for a refused call.
3. If one model stays down, the owner can switch `agent_model` to another allowed model and deploy. See [`model-proxy.md`](model-proxy.md).

## Alarm drill

Proves that an error reaches the owner (M0.9 acceptance). Run it at least once per phase, and after changing the alarms or the topic.

1. Keep an environment running: `gh workflow run deploy -R shipsures/shipsure -f environment=dev -f keep_hours=1`, and wait for the deploy job to pass.
2. `gh workflow run alarm-drill -R shipsures/shipsure -f environment=dev`. The workflow (`scripts/runtime-alarm-drill.sh`):
   - runs `shipsure-worker alarm-check` with the worker's task definition, which logs one `ERROR` line;
   - waits for `shipsure-<env>-worker-errors` to reach `ALARM`;
   - checks that the alarm's runbook link resolves to a section of this page;
   - waits for `OK` again.
3. The owner confirms the "ALARM" email from `shipsure-ops-alerts`, naming `shipsure-<env>-worker-errors` and its runbook link. The workflow itself checks that the alarm clears. Record the run id and the result in the progress note.

If no email arrives while the workflow passed, the subscription is not confirmed: SNS → Topics → `shipsure-ops-alerts` → Subscriptions.
