# Phase 1 checks: findings (M1.0)

- Plan: `docs/phases/phase-1-plan.md` M1.0. Throwaway code lives on `spike/m1-0-agentcore-vpc`, which is never merged.
- Account: the one Free plan account, `eu-north-1`. Spike resources were tagged `environment = spike`. All of them were deleted the same day, and the deletion was verified: no VPC, instance, endpoint, runtime, repository or role left.

## Alert-rule proofs (decision 0032)

Each proof is a deliberate action, followed by the EventBridge or CloudWatch record, the SNS delivery count, and the owner confirming the email.

| Rule (`infra/bootstrap/alerts.tf`) | Action | Record | Email |
| --- | --- | --- | --- |
| Security group opened to the world | Throwaway group in the dev VPC, port 443 opened to `0.0.0.0/0`, deleted at once (2026-12-21 10:32 UTC) | `TriggeredRules` = 1; SNS 2 published, 2 delivered, 0 failed (with the KMS proof) | Owner confirmed |
| KMS key deletion scheduled | Throwaway key, deletion scheduled (7-day window) | `TriggeredRules` = 1 | Owner confirmed |
| IAM change outside CI | Spike roles created with the admin sign-in (2026-12-20 and 2026-12-21) | Metric 28 (12-20) and 4 (12-21); alarm history "Successfully executed action … shipsure-security-alerts" | Delivered by SNS |
| Trail or Config stopped | Config recorder stopped and started again within 2 s, with the owner's approval (2026-12-21 10:44 UTC) | `TriggeredRules` = 1; SNS 1 delivered | Delivered by SNS |
| Root sign-in | Needs the owner to sign in as root | — | Open (owner) |
| Sign-in without MFA | Fires on the same root sign-in while root has no MFA | — | Open (owner) |
| Organisation or Control Tower change | **Not provable safely.** Creating or joining an organisation ends the Free plan credits (0029) | — | Not provable; recorded for the owner |

## AgentCore on the Free plan

**Billing.** Spike S2's AgentCore usage on 2026-12-20 (USD 0.0014) was fully offset by credits (Cost Explorer, record type `Credit`).

**`VPC` network mode** (throwaway VPC; private subnets with no internet route; a squid allow-list proxy in a public subnet):

1. **Image pull goes through our VPC.** With no route out, creating the runtime failed after 8.5 minutes: "Couldn't reach the container registry or its Amazon S3 layer storage … check VPC endpoints (including the S3 gateway endpoint), NAT, and security group egress". Sandboxes in `VPC` mode therefore need ECR (`ecr.api`, `ecr.dkr`) and S3 endpoints, or NAT.
2. **AgentCore is now refused on this account.**
   - After the endpoints were added, `CreateAgentRuntime` was refused with `AccessDeniedException … not authorized to perform: bedrock-agentcore:CreateAgentRuntime`, even for the admin role and in `PUBLIC` mode.
   - The same call had succeeded at 10:41 UTC that day and on 2026-12-20.
   - Reading and listing runtimes still work.
   - AWS's Free Tier page lists AgentCore as "Paid plan exclusive". This matches AWS starting to enforce that.

   The reachability probe could therefore not run.

**Also found:** on the Free plan, EC2 allows only `free-tier-eligible` instance types. In `eu-north-1` those are `t3.micro`, `t3.small`, `t4g.micro`, `t4g.small`, `c7i-flex.large` and `m7i-flex.large`. `t4g.nano` was refused.

**Consequence:** build sandboxes use the fallback in decision 0033, Fargate tasks in the sandbox VPC. That is proposed in [0034](../decisions/0034-sandboxes-on-fargate.md). The egress design carries over unchanged: private subnets with no route out, an allow-list proxy, and VPC endpoints for image pulls.

## Model calls on the credits

The test calls on 2026-12-21 (Qwen3 Coder, Devstral 2 and others; decision 0033) had not yet appeared in Cost Explorer when this was written. They are re-checked before M1.8.
