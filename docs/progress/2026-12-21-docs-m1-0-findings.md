# M1.0 findings: alert proofs, AgentCore refused, Fargate sandboxes proposed

- **Alert proofs.** Proven: security group open to the world, KMS deletion scheduled, IAM change outside CI, trail or Config stopped (with the owner's approval). Open: root sign-in and sign-in without MFA (they need the owner). The organisation-change rule cannot be proven safely, which is recorded. Details in `docs/phases/phase-1-spikes.md`.
- **AgentCore:**
  - spike S2's usage was covered by the credits;
  - `VPC` mode needs ECR and S3 endpoints for the image pull;
  - since 2026-12-21, `CreateAgentRuntime` is refused on this account (Free plan, "Paid plan exclusive").
- **Proposed:** decision 0034, one Fargate task per session with no task role. Amendments in plan section 08, `AGENTS.md` §4 and phase-1-plan M1.6; TM-005 updated.
- **Free plan EC2:** only six instance types are allowed (`t4g.nano` refused).
- **Spike resources:** all deleted and verified (code on `spike/m1-0-agentcore-vpc`). The KMS test key is pending deletion (7 days).
- **Next:** the owner reviews 0034. M1.1 (data model) and M1.3 (templates) can start. Bedrock model billing is re-checked before M1.8.
