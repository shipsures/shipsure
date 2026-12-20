# 0014. Region: eu-north-1 (Stockholm)

- Status: Accepted; the AgentCore Runtime check is answered: available in eu-north-1 (spike S2, 2026-12-20, `docs/phases/phase-0-spikes.md`)
- Date: 2026-12-18
- Deciders: owner (Swedish market), agent (region choice)
- Plan sections affected: `13-hosting-models-isolation-and-regions.md`, `08-builder-chat-agent-and-build-sandbox.md`

## Context

The plan says a region is supported only when every catalog capability, including the build sandbox, is available there. Swedish market and data residency point to Stockholm.

Checked 2026-12-18, the sources disagree about AgentCore in Stockholm:
- AgentCore release notes say Runtime and Tools launched in Europe (Stockholm), bringing the full capability set there.
- An AWS announcement (Nov 2026) lists Stockholm among regions with AgentCore runtime instances.
- The "Supported AWS Regions" docs page lists Stockholm under regions with only Gateway, Identity and Memory.
- The newer "AgentCore Runtime" (Sep 2026) announcement does not list Stockholm.
- **Added 2026-12-18:** the official AWS Price List file for AgentCore in `eu-north-1` (version 2026-11-30) contains consumption-based Runtime prices (v1 and v2: USD 0.1276 per vCPU-hour, 0.0169 per GB-hour on v2), runtime instances and committed baseline. Strong evidence the Runtime is offered in Stockholm. The live API check below still decides.

## Decision

- Control plane, workloads and all data: `eu-north-1`.
- CloudFront, WAF for CloudFront, and ACM certificates for CloudFront are global/`us-east-1` by AWS design; that is expected and holds no customer data.
- **Check in M0.4/M0.6:** once the wl-dev account exists, confirm AgentCore Runtime in `eu-north-1` from the live console/API, and spike S2 runs there.
- **Fallback if not available:** build sandboxes only in the nearest EU region that has it (`eu-central-1` Frankfurt or `eu-west-1` Ireland). Sandboxes hold code and seed data only, never production data, so data stays in the EU. That fallback needs its own decision note.
- Every other service a phase uses is confirmed available in `eu-north-1` when that phase is planned (SES tenants, End User Messaging, etc.).

## Sources

- https://docs.aws.amazon.com/bedrock-agentcore/latest/devguide/release-notes.html
- https://docs.aws.amazon.com/bedrock-agentcore/latest/devguide/agentcore-regions.html
- https://aws.amazon.com/about-aws/whats-new/2026/11/agentcore-aws-regions/
- https://aws.amazon.com/about-aws/whats-new/2026/09/new-agentcore-runtime-generally-available/
