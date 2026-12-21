# 0034. Build sandboxes run as Fargate tasks while the account is on the Free plan

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends:
  - [0014](0014-region-eu-north-1.md) and [0033](0033-phase-1-free-build.md): the sandbox runtime;
  - `docs/BRIEF.md` stack table, "Bedrock AgentCore Runtime sandboxes" (a default the owner may change by decision note).
- Plan sections affected: `docs/plan/08-builder-chat-agent-and-build-sandbox.md`, `docs/phases/phase-1-plan.md` (M1.6)

## Context

M1.0 found (`docs/phases/phase-1-spikes.md`):

- AgentCore Runtime is now refused on this Free plan account: `CreateAgentRuntime` is denied even for the admin role, in both network modes. AWS lists AgentCore as "Paid plan exclusive".
- AgentCore in `VPC` mode pulls images through our VPC, so it would need ECR and S3 endpoints anyway.
- Fargate runs on this account and is covered by the credits. The platform has used it since Phase 0.

Decision 0033 named Fargate as the fallback.

## Decision

While the account is on the Free plan, **each builder session runs in its own Fargate task** (arm64) in the sandbox VPC. The design:

| Concern | Design |
| --- | --- |
| Isolation | One task per session; each Fargate task has its own isolation boundary and shares no kernel with other tasks. Sandbox tasks run in a separate ECS cluster and a separate VPC from the platform, with no route between them. Only the owner and invited testers use sandboxes (0033) |
| Credentials | **No task role**, so there are no AWS credentials in the sandbox. The execution role can only pull the sandbox image and write its log stream. Only the repository-scoped GitHub token (TM-048) and a per-session model-proxy credential (TM-015) go in, short-lived |
| Network | Private subnets with no internet route. Outbound only to the allow-list egress proxy (TM-054). The security group allows egress only to the proxy and the VPC endpoints |
| Image pull and logs | VPC endpoints for `ecr.api`, `ecr.dkr`, `logs` (interface, one zone) and S3 (gateway, free). They are created with the environment and destroyed with it |
| Egress proxy | A small Fargate task in a public subnet, like the other platform services. Free plan EC2 types are limited, and EC2 is not needed |
| Lifecycle | The worker starts the task on session start and stops it after the idle timeout. A resumed session clones its `work/<session-id>` branch again, because checkpoints are commits, so no workspace disk has to persist |
| Abstraction | Behind `create_sandbox` in `crates/providers/aws`. Moving to AgentCore later changes only the provider implementation |

**AgentCore returns** when the account moves to the Paid plan or the organisation (decision 0029 checkpoints), if it is then available. That return needs its own decision note.

## Consequences

- **Slower start than AgentCore.**
  - S2 measured 1.4 s to a pre-warmed AgentCore instance.
  - A Fargate task starts in tens of seconds plus the image pull. M1.6 measures it.
  - For testers this is acceptable. A warm pool is a later option.
- **Cost:**
  - Fargate per running hour at the size chosen in M1.6 (checked against the AWS Price List then);
  - interface endpoints at roughly USD 0.01 per hour each while an environment is up (three in one zone);
  - all within the credits, because environments are ephemeral.
- **Threat model:** TM-005's control becomes "one Fargate task per session in its own VPC, with no task role". The test stays the same: from inside a sandbox, the platform VPC, metadata, private ranges and hosts off the list are unreachable.
- **Metadata endpoint:** Fargate exposes the task metadata endpoint (`169.254.170.2`). Without a task role it serves no credentials. M1.6 tests that no credentials are served.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| AgentCore Runtime (brief default) | Refused on this account since 2026-12-21 |
| EC2 instances per session | Free plan EC2 types are limited, and instances need more hardening (images, patching) than Fargate tasks |
| Upgrade to the Paid plan for AgentCore | The owner keeps the build free (0033). Upgrading stays the owner's call at the 0029 checkpoint |
