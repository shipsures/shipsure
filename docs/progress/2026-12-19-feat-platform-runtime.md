# M0.8 step 10: platform runtime layer (code and plan only)

**Done**
- `infra/modules/platform-runtime` and the root module `infra/platform/runtime`: the temporary layer of an environment (decisions 0025, 0026, 0027). It reads the base layer's outputs from its state.
  - Network:
    - one NAT gateway, so the API can reach Cognito's token and key endpoints;
    - interface endpoints in one zone for ECR, logs, Secrets Manager and SQS;
    - security groups for the named flows only: CloudFront and web → load balancer, load balancer → api and web, api and worker → database, tasks → endpoints and HTTPS.
  - Edge:
    - an **internal** load balancer (HTTP 80; `/v1/*` → api, everything else → web) behind a CloudFront VPC origin;
    - CloudFront: `cloudfront.net` address, caching disabled, every viewer header forwarded, HTTPS only for viewers;
    - WAF in us-east-1 with AWS IP reputation, known-bad-inputs and common rules, and a rate limit of 1000 requests per 5 minutes per IP.
  - Identity: a Cognito app client per run (callback is this run's address), code flow, client secret, managed login.
  - Data:
    - RDS PostgreSQL 18.7 on db.t4g.micro, encrypted with the environment's key, `rds.force_ssl=1`, data subnets only, single-AZ, 1-day backups;
    - master and application passwords generated and stored in Secrets Manager.
  - Compute:
    - ECS Fargate arm64 with services `api`, `worker` and `web`, plus a `migrate` task definition;
    - images by digest only; non-root, read-only root filesystem, all capabilities dropped;
    - container health checks; circuit breaker with rollback; ECS exec off.
  - Roles:
    - execution and task roles under `/shipsure-runtime/` with the runtime boundary;
    - the worker alone may use the queue.
  - Every resource carries `expires-at` for the reaper.
- Deploy role: may read **only this environment's platform secrets** (`shipsure-<env>-*`), because OpenTofu reads them back on refresh; their values are in the encrypted state it can already read. Other secrets stay denied. `verify-deploy-roles` now checks: another environment's secret denied, a non-platform secret denied, its own platform secret allowed.
- CI validates `infra/platform/runtime`.

**Verified**
- `tofu validate`. Read-only plan for staging against the real accounts (reading the real base state; placeholder image digests; nothing applied): **70 to add**, 0 change, 0 destroy.
- Checkov: 721 passed, 0 failed; skips have reasons (most are decision 0026's HTTP hop and the temporary environment's settings).

**Not done**
- Nothing applied: the runtime costs about USD 0.21 per hour while it exists. The deploy workflow (build, push and sign images, apply, migrate, test, destroy) and the reaper come next. The owner is asked before the first run.
- The deploy-role change needs a `bootstrap-apply` after merge.
