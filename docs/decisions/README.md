# Decision notes

One file per decision: `NNNN-short-slug.md`, numbered in order, never renumbered.

## Rules

- A decision note is the **only** way to change the stack, a default in the brief, a threshold, a lint exception, an IAM scope or anything the plan marks Open.
- Status is one of: `Proposed` (awaiting owner), `Accepted` (owner approved, or fixed by the brief), `Superseded by NNNN`, `Rejected`.
- Never edit the decision text of an Accepted note. To change it, write a new note that supersedes it, and set the old one's status to `Superseded by NNNN`.
- When a note changes what the plan says, correct the plan file in `docs/plan/` in the same pull request and add an amendment line there that links back to the note.
- Code may depend only on `Accepted` notes.

## Template

```markdown
# NNNN. Title

- Status: Proposed | Accepted | Superseded by NNNN | Rejected
- Date: YYYY-MM-DD
- Deciders: owner | brief
- Plan sections affected: docs/plan/NN-....md

## Context
What forces the decision. Quote the plan or brief where they disagree.

## Decision
What we will do, stated plainly.

## Consequences
What becomes easier, what becomes harder, what must change in the plan, code or docs.

## Alternatives considered
Each option and why it was not chosen.
```

## Index

| # | Decision | Status |
| --- | --- | --- |
| [0001](0001-platform-stack.md) | Platform stack fixed by the brief | Accepted |
| [0002](0002-control-plane-in-rust.md) | Control plane in Rust with Actix Web, not TypeScript | Accepted |
| [0003](0003-infrastructure-code-opentofu.md) | Infrastructure code in OpenTofu, not Pulumi | Accepted |
| [0004](0004-jobs-on-sqs-with-outbox.md) | Jobs on SQS fed by a transactional outbox, not a Postgres queue | Accepted |
| [0005](0005-generated-app-stack-menu.md) | Generated-app stack menu and recommendation rubric | Accepted |
| [0006](0006-platform-sign-in-cognito.md) | Platform sign-in on Amazon Cognito | Accepted |
| [0007](0007-repository-layout-and-provider-trait.md) | Repository layout and the `Provider` trait | Accepted |
| [0008](0008-aws-account-structure.md) | AWS multi-account structure | Accepted, suspended by 0029 |
| [0009](0009-proposed-additions-in-scope.md) | Which proposed additions are in scope | Accepted |
| [0010](0010-phase-0-scope.md) | Phase 0 scope: brief's engineering list replaces the plan's | Accepted |
| [0011](0011-owner-answers-phase-0.md) | Owner answers to the Phase 0 questions | Accepted |
| [0012](0012-swedish-market-first.md) | Swedish market first | Accepted |
| [0013](0013-development-budget.md) | Development budget of about USD 60 per month: ephemeral environments | Accepted, amended by 0029 |
| [0014](0014-region-eu-north-1.md) | Region: eu-north-1 (Stockholm) | Accepted (AgentCore confirmed by spike S2) |
| [0015](0015-product-name-shipsure.md) | Product name: Shipsure | Accepted, trademark check open |
| [0016](0016-public-repository.md) | The platform repository is public | Accepted |
| [0017](0017-business-documents-private.md) | Business documents stay out of the public repository | Accepted |
| [0018](0018-org-two-factor-off.md) | Organisation-wide two-factor requirement off for now | Accepted |
| [0019](0019-agent-github-identity.md) | A separate GitHub identity for the agent's pull requests: the `shipsures-agent` app | Accepted |
| [0020](0020-toolchain-and-task-runner.md) | Tool pinning (mise), task runner and git hooks (lefthook) | Accepted |
| [0021](0021-aws-signup-advanced.md) | Create the management account with "Sign up for AWS (advanced)" | Superseded by 0029 |
| [0022](0022-four-member-accounts-for-now.md) | Four member accounts for now; wl-dev deferred | Superseded by 0029 |
| [0023](0023-aws-foundations-design.md) | AWS foundations design (M0.5) | Superseded by 0029 |
| [0024](0024-ci-pipeline-design.md) | CI pipeline design (M0.7) | Accepted |
| [0025](0025-thin-slice-cheap-environments.md) | Thin slice on cheap temporary environments (M0.8) | Accepted (domain deferred), amended by 0029 |
| [0026](0026-temporary-cloudfront-address.md) | Temporary CloudFront address until the domain is bought | Accepted (temporary) |
| [0027](0027-sessions-held-by-the-api.md) | Sign-in sessions are held by the API | Accepted |
| [0028](0028-image-signing-cosign.md) | Container images are signed with Sigstore cosign (keyless) | Accepted |
| [0029](0029-demo-build-one-free-account.md) | Build the demo in one AWS account on the Free plan, without an organisation of our own | Accepted (PR #32) |
| [0030](0030-account-limited-to-eu-north-1.md) | The account can create nothing outside eu-north-1: alerts from the trail log, WAF on the load balancer | Accepted (PR #33) |
| [0031](0031-observability-baseline.md) | Observability baseline: OpenTelemetry through a collector sidecar, alarms on AWS metrics (M0.9) | Accepted (PR #41) |
| [0032](0032-phase-0-deferrals.md) | Phase 0 deferrals: spike S1 and the alert-rule proofs | Accepted (owner, 2026-12-20) |
| [0033](0033-phase-1-free-build.md) | Phase 1 on the Free plan: a model-neutral agent on Bedrock, testers-only sandboxes, app repositories in their own organisation | Accepted (PR #54) |
| [0034](0034-sandboxes-on-fargate.md) | Build sandboxes run as Fargate tasks while the account is on the Free plan | Accepted (PR #56) |
| [0035](0035-control-plane-ids-and-tables.md) | Control-plane id format, new id prefixes (`msg_`, `inv_`, `use_`), `invitations` and `builder_sessions` tables | Accepted (PR #57) |
| [0036](0036-workspace-access-api.md) | Workspace access: route roles, invitations bound to an address, a cap of three workspaces, per-route rate limits, idempotent create | Accepted (PR #58) |
| [0037](0037-platform-admins-and-tester-invitations.md) | Platform admins with an authenticator app invite testers; platform audit log | Accepted (PR #59) |
| [0038](0038-templates-and-sdk-layout.md) | Templates and the SDK as their own workspaces; template auth module design; frontend templates | Accepted (PR #61) |
| [0039](0039-stack-recommendation.md) | Stack recommendation at project creation: rubric v1, cost difference, template commit in the audit log | Accepted (PR #61) |
| [0040](0040-app-repositories-on-github.md) | App repositories in a free GitHub organisation, public for now; the platform GitHub App, rulesets, scoped tokens, signed webhooks | Accepted (PR #62) |
| [0041](0041-sandbox-egress-and-preview.md) | Sandboxes, the egress proxy and the preview proxy: sandbox VPC, DNS Firewall, preview tokens, one sandbox per tester, idle stop | Accepted (PR #63) |
| [0042](0042-config-daily-recording.md) | AWS Config records daily while on the Free plan; the December 2026 budget brake | Accepted (PR #66) |
| [0043](0043-builder-chat-checkpoints-and-undo.md) | The builder: chat with the key check, checkpoints and undo as new commits, the event stream, the preview in a frame | Accepted (PR #72) |
| [0044](0044-agent-framework-ai-sdk.md) | The agent framework: the AI SDK, talking only to the model proxy | Accepted (PR #76) |
| [0045](0045-model-proxy.md) | The model proxy: platform VPC behind its own CloudFront, a per-session credential, redaction, budgets and the USD 5 monthly cap | Accepted (PR #76) |
| [0046](0046-waf-scope-for-the-model-proxy.md) | The WAF's body rules skip the model proxy's host; the proxy guards those bodies itself | Accepted (PR #81) |
| [0047](0047-evaluation-suite.md) | The evaluation suite and spike S1: cases through the real builder on staging, results per run in S3, within the USD 5 cap | Proposed |
| [0048](0048-agent-step-limit.md) | The agent's step limit: 60 tool steps per request (was 25 in 0044) | Accepted |
| [0049](0049-config-records-lasting-resources.md) | AWS Config records only lasting and security-relevant resources (amends 0042) | Accepted |
| [0050](0050-long-chat-messages.md) | Chat messages up to 16,000 characters, past the WAF's 8 KB body rule; drawn pictures for now | Accepted |
| [0051](0051-agent-answers-under-the-idle-limit.md) | Agent answers of at most 4,096 tokens, under the 60-second idle limit; a dropped answer continues in parts | Accepted |
| [0052](0052-builder-shows-agent-activity.md) | The builder shows what the agent is doing: five fixed kinds through the model proxy and the event stream | Accepted |
| [0053](0053-agent-edits-files-in-parts.md) | The agent changes files in parts (`edit_file`, `append_to_file`), so no tool call has to exceed the 4,096-token answer cap | Accepted |
| [0054](0054-sandbox-scan-exception-alpine.md) | A 14-day scan exception (until 2027-01-13) for two unpatched Alpine findings, sandbox image only | Accepted |

## Open owner decisions

This is the live status of every owner decision. Keep it here only. Numbers follow the plan's original open-decisions list; commercial details (prices, warranty, reviewer pay, risks) are kept privately by the owner (decision [0017](0017-business-documents-private.md)).

| # | Decision | Status | Resolution | Needed by |
| --- | --- | --- | --- | --- |
| 1 | Product name | Resolved, trademark check open | **Shipsure**, domain `shipsure.se` ([0015](0015-product-name-shipsure.md)) | Before buying the domain |
| 2 | Launch backend stack | Resolved | Rust with Actix Web ([0005](0005-generated-app-stack-menu.md)) | — |
| 3 | Control-plane language | Resolved | Rust with Actix Web; Next.js web app ([0002](0002-control-plane-in-rust.md)) | — |
| 4 | Infrastructure tool | Resolved | OpenTofu ([0003](0003-infrastructure-code-opentofu.md)) | — |
| 5 | Platform sign-in | Resolved | Amazon Cognito ([0006](0006-platform-sign-in-cognito.md)) | — |
| 6 | First customer segment | Resolved | Agencies and freelancers in Sweden ([0011](0011-owner-answers-phase-0.md)) | — |
| 7 | Agent SDK and model provider | Resolved | A model-neutral agent on Bedrock ([0033](0033-phase-1-free-build.md)): the AI SDK behind the model proxy ([0044](0044-agent-framework-ai-sdk.md), [0045](0045-model-proxy.md)); the model is chosen by the evaluation suite in M1.9 | — |
| 8 | First AWS region | Resolved | `eu-north-1` Stockholm; AgentCore Runtime available there (spike S2, [0014](0014-region-eu-north-1.md)) | — |
| 9 | Repositories for lower tiers | Recommended | A platform-owned GitHub organisation. Whether customer repositories live in `shipsures` or a separate organisation is decided in the Phase 1 plan | Phase 1 |
| 10 | Review response targets | Open | Owner decision (details kept privately) | Phase 4 |
| 11 | Prices and allowances | Open (Owner) | Owner decision (details kept privately) | Phase 4 |
| 12 | Trial | Open | Owner decision (details kept privately) | Phase 4 |
| 13 | Warranty terms | Open (Owner) | Owner decision (details kept privately) | Draft Phase 4, final Phase 7 |
| 14 | Reviewer sourcing and pay | Open (Owner) | Owner decision (details kept privately) | Phase 5 |
| 15 | Licence for the SDK and modules | Open | Owner decision (details kept privately) | Phase 5 |
| 16 | Azure isolation unit | Open | Environment per customer, re-checked against quotas | Phase 6 |
| 17 | Development budget and environment model | Resolved, amended | Ephemeral environments ([0013](0013-development-budget.md)); while on the AWS Free plan, about USD 15 a month of credits ([0029](0029-demo-build-one-free-account.md)) | — |
| 18 | Swish in generated apps' payments | Open | Ask in Phase 3 ([0012](0012-swedish-market-first.md)) | Phase 3 |
| 19 | GitHub organisation | Resolved | `shipsures`, public repository `shipsure` ([0011](0011-owner-answers-phase-0.md), [0016](0016-public-repository.md)) | — |
| 20 | Public or paid-private platform repository | Open | Public for now; revisit | Phase 4 |
| 21 | Token budget for spikes and the eval suite | Resolved | Models on Bedrock paid by the AWS credits, hard cap starting at USD 5 a month ([0033](0033-phase-1-free-build.md)); Claude on Bedrock refused on this account (tested 2026-12-21) | Phase 1 |
| 22 | AWS account model for the demo | Resolved | One account on the Free plan, no organisation of our own ([0029](0029-demo-build-one-free-account.md)) | Before the new account is set up |
| 23 | Upgrade the Free plan account or let it close | Open | Decide about five months after sign-up, or when credits fall below USD 25 ([0029](0029-demo-build-one-free-account.md)) | Free plan month 5 |
| 24 | Return to a multi-account organisation | Open | Required before customer code, real customer data or production on AWS ([0029](0029-demo-build-one-free-account.md), [0008](0008-aws-account-structure.md)) | Before Phase 2 |
