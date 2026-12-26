# Temporary environments: deploy, check, destroy

Dev and staging run only when needed (decision 0025). The base layer (data, image registry, user pool) stays; the runtime layer (network, load balancer, CloudFront, database, containers) is created for a run and destroyed afterwards. It costs about USD 0.21 an hour while it exists.

## Deploy

**On every merge to `main`** that changes the apps, the images, the runtime infrastructure or the deploy scripts, **deploy** runs for `staging` with `keep_hours = 0`: create, check, destroy, with no manual step (M0.8). Docs-only merges do not deploy. Merges are coalesced: at most one staging run runs and one waits, and a newer merge replaces the waiting run (decision 0029). A merge run that follows a kept staging updates it and then destroys it.

**By hand**, for dev or to keep an environment: GitHub → Actions → **deploy** → Run workflow (branch `main` only), or `gh workflow run deploy -f environment=staging -f keep_hours=1`:

- `environment`: `staging` or `dev`.
- `keep_hours`: `0` destroys the environment as soon as the checks finish; `1`–`8` keeps it for that many hours so you can use it. The reaper then destroys it.

The run builds the three images once, scans them (fails on high or critical), pushes them to the dev registry, signs them by digest (decision 0028), verifies the signatures, applies the runtime layer with those digests, runs the database migration task, waits for stable services, runs `scripts/smoke-test.sh` against the public address, sends a ping through the queue, runs the Playwright sign-in test with a temporary test user, checks that every service's rollout completed and no container is unhealthy (`scripts/runtime-health-check.sh`), and deploys a deliberately broken api revision to prove the automatic rollback. The address is in the run summary.

A failed or cancelled run is always destroyed. **Cancelling any deploy run destroys the environment, even one that another run is keeping up** (they share it): the destroy job runs whenever `deploy` did not succeed, and a cancelled `deploy` counts. To keep staging up after a merge, let the merge's push deploy finish, then dispatch the kept run (2026-12-26: cancelling #84's push deploy tore down a kept staging that the owner was using).

## Destroy now

Run **reaper** by hand after the expiry, or run **deploy** with `keep_hours = 0` (it ends by destroying). The reaper runs at :17 and :47 every hour and destroys any runtime layer past its `expires_at`; a runtime whose expiry cannot be read is treated as expired.

## When a step fails

| Step | What to check |
| --- | --- |
| Scan | The grype table in the log names the package. Update the base image or dependency; never ignore a high finding without an owner-approved decision note. |
| Verify image signatures | The image was not signed by `deploy.yml` on `main`, or Sigstore was unavailable. Never skip the check; re-run once Sigstore is back. |
| Plan and apply | The error is printed with account ids replaced by `<id>`. The destroy job cleans up what was created. |
| Migrate the database | CloudWatch log group `/shipsure/<env>/migrate`. |
| Wait for stable services | ECS console → cluster → service events; log groups `/shipsure/<env>/api`, `/worker`, `/web`. The circuit breaker rolls back a failing deployment. |
| Services stayed healthy | The step names the service and the container. A first rollout has nothing to roll back to, so the circuit breaker only marks it `FAILED` while the last task keeps serving: read that service's events and its container health check (for web: it must listen on `0.0.0.0`, decision note in `docs/progress/2026-12-26-fix-eval-agent-model-var.md`). |
| Smoke test | Each `FAIL` line names what it proves. |
| Queue round trip | Log group `/shipsure/<env>/worker`: the ping task's stream has `ping queued`; the service's streams should show `ping handled` with the same id. Check the queue and the dead-letter queue. |
| Sign-in test | The Playwright output names the failed expectation. The test user is deleted even when the test fails. |
| Rollback drill | ECS service `api` events. The broken revision is deregistered when the drill ends. |

## Settings

The workflows read these GitHub **environment** secrets (`dev`, `staging`); values never appear in the repository (decision 0016):

| Secret | Holds |
| --- | --- |
| `AWS_CI_DEPLOY_ROLE_ARN` | `shipsure-ci-deploy-<env>`, assumed from GitHub's OIDC token (decision 0029: one account, no role chaining) |
| `RUNTIME_TFVARS` | `infra/platform/runtime/<env>.tfvars` (see `runtime.example.tfvars`) |
| `RUNTIME_BACKEND_HCL` | Backend settings with key `platform/<env>/runtime/terraform.tfstate` |
| `IMAGE_REGISTRY` | The dev ECR registry host (`<account>.dkr.ecr.eu-north-1.amazonaws.com`) |
