# Phase 0 spikes: findings (M0.6)

- Plan: `docs/phases/phase-0-plan.md` M0.6. The owner approved creating and deleting the spike resources on 2026-12-20. S1 is deferred ([0032](../decisions/0032-phase-0-deferrals.md)).
- Code: throwaway, on branches that are never merged: `spike/s2-agentcore`, `spike/s3-worker-stack`.
- Account: the one Free plan account, `eu-north-1`. Every spike resource was named `shipsure-spike-*` or `spike-app-*`, tagged `environment = spike`, and deleted the same day.

## S1. Agent task success (deferred)

Not run: it needs a Claude API token budget (Q10). Deferred by the owner (decision 0032). It must run before Phase 1 work depends on its findings.

## S2. AgentCore Runtime in `eu-north-1`

**Question:** is AgentCore Runtime available in `eu-north-1`, and how fast does a preview start in it?

**Method.**
- A minimal container (Python, `GET /ping` and `POST /invocations` on port 8080, arm64), assembled with `crane` in a throwaway ECR repository.
- An execution role limited to that repository and the runtime's log groups.
- Runtime `shipsure_spike_s2` in network mode `PUBLIC`.
- Three new sessions, each followed by three calls in the same session. Timed from this machine with the AWS CLI.

**Findings.**

| Measure | Result |
| --- | --- |
| Available in `eu-north-1` on this account | **Yes.** The control-plane and data-plane APIs answer; the Free plan does not block them |
| Runtime create → `READY` | **210 s** (one-time per runtime version) |
| First call in a new session | 1.88–1.94 s round trip; about **1.4 s** after subtracting the CLI's own start-up (about 0.5 s, measured) |
| Later calls in the same session | 0.55–0.71 s round trip; about **0.1–0.2 s** in the service |
| Isolation | **Each new session got its own instance**: the per-process call counter restarted at 1 for every new session, and continued within a session |
| Pre-warming | The instance serving a new session had been running for about 130 s already, so AgentCore starts instances ahead of demand. The 1.4 s is the time to assign a ready instance, **not** a container cold start |
| Price (AWS Price List, Stockholm, 2026-11-30) | Consumption-based: vCPU **USD 0.0895/vCPU-hour** (or 0.1276 for "v2"), memory **USD 0.00945/GB-hour** (or 0.0169). A preview session of 2 vCPU and 4 GB, fully busy, costs about **USD 0.22–0.32 an hour**. Idle I/O wait is not charged under the consumption model |
| Left behind | Nothing: runtime, role, repository and log groups deleted; verified empty |

**Not measured, and why.**
- A true cold start with the real agent-runner image (Node, the Claude Agent SDK, a dependency cache). The spike image was tiny and the instances were pre-warmed. That needs the runner image (Phase 1) and S1's budget.
- The effect of the install cache.
- `VPC` network mode, which the sandbox egress allow-list needs (TM-005, brief §5 "sandbox egress through an allow-list"). `PUBLIC` mode gives the sandbox open internet egress, which is not acceptable beyond a spike.

**Recommendation.**
- Keep AgentCore Runtime for build sandboxes in `eu-north-1` (decision 0014's open check is answered: available).
- In Phase 1, use `VPC` network mode with egress through an allow-list, and measure the real runner image's start time before promising the "live preview" latency to customers.

## S3. The worker applies and destroys a per-app stack

**Question:** can the worker apply and destroy a per-app stack, and how are its credentials scoped? Measures: apply and destroy times, leftover billable resources, credential scoping.

**Method.**
- **Shared spike base** (applied by the owner's admin sign-in): a throwaway VPC with two public subnets (no NAT), a load balancer with one listener, an ECS cluster, a bucket, an execution role and the worker role.
- **Per-app stack** (plan section 13), in its own OpenTofu state per app:
  - a security group that only the load balancer may reach;
  - a target group and a path rule on the shared listener;
  - a task role limited to the app's bucket prefix and its secret;
  - a secret under `spike-apps/<app>/`;
  - a Fargate service with one arm64 task.
- **The worker** applies and destroys three apps. It assumes the worker role **once per app, with a session tag `spike-app=<app id>`**. The role's policy lets a session create and change only resources carrying its own tag or named after its own app: security groups and their rules, target groups and listener rules, the ECS service, the task role under `/spike-apps/<app>`, secrets under `spike-apps/<app>/`.

**Findings.**

| Measure | Result |
| --- | --- |
| Apply, per app, as the worker | **61 s and 82 s** for a fresh stack (10 resources), most of it waiting for the ECS service to be stable behind the load balancer. A third run took 221 s because it replaced a service left half-created by the first attempt (below) |
| Destroy, per app, as the worker | **156–166 s** (10 resources); most of it is ECS draining and the load balancer deregistering the target |
| Shared base | Apply about 2 minutes; destroy **25 s** |
| Reachability | Every app answered through the shared load balancer on its own path |
| Leftovers after destroy | **Nothing billable.** The load balancer, VPC, subnets, security groups and rules, target groups, secrets (recovery window 0), roles, bucket and log group are gone. ECS keeps the cluster, the services and the task definitions as `INACTIVE` records, which cost nothing. The tagging API kept listing deleted resources for a while after deletion, so leftover checks must ask each service, not the tagging index |
| Credential scoping | App 1's session: may change its own security group (dry run: "would have succeeded"). **Refused:** changing app 2's security group, deleting app 2's service, reading app 2's secret, deleting the shared load balancer, creating a role outside `/spike-apps/<app>` |

**Problems found while running it** (findings in their own right):
1. **New IAM roles are not usable at once.** The first apply, right after the worker role was created, was refused even for reads. The worker must wait for IAM to propagate, or the role must exist long before it is used.
2. **Tag conditions and new sub-resources.** "The resource must carry the session's app tag" can never be true for a security group **rule** that is being created: the rule is a separate resource with no tags yet. The permission has to be split: the group must carry the tag, and the new rule must be *created with* it (`aws:RequestTag`). The same pattern applies to every "create a child resource" call. The first attempt hit this: the service could not pull its image or pass health checks, and the apply timed out after 20 minutes.
3. **A failed apply leaves half-created resources** (here, an ECS service stuck pending). The next apply replaced it cleanly from the per-app state, which supports one state per app.

**Not covered.**
- The per-app database and login. The Free plan allows only two RDS instances (decision 0029, found 2026-12-19), and a database per app is a logical database and role on a shared instance, which is SQL, not IAM. Phase 2 covers it.
- Private subnets with VPC endpoints instead of public IPs for tasks: a production requirement (brief §5 Network). The spike used public IPs only to avoid NAT costs.
- Cross-account workloads (Phase 2 returns to an organisation with `wl-prod`, decision 0029 checkpoint 2).

**Recommendation for Phase 2.**
- The worker applies each app's stack with OpenTofu, one state per app. It assumes a dedicated role with a **per-app session tag**, and its policy uses `${aws:PrincipalTag/...}` both in resource ARNs and in tag conditions, including the "created with the tag" form for child resources.
- That gives per-app least privilege without one role per app.
- Budget about 1–1.5 minutes per app apply and 2.5–3 minutes per destroy at this size.

## Owner decisions needed

- None to close Phase 0. S1 waits for Q10 (decision 0032).
- For Phase 1: accept AgentCore Runtime with `VPC` network mode as the sandbox. A decision note follows with the Phase 1 plan.
