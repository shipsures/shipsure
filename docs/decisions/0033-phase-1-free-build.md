# 0033. Phase 1 on the Free plan: no model tokens yet, testers-only sandboxes, app repositories in their own organisation

- Status: Proposed (owner's answers in the session of 2026-12-21; accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends: [0029](0029-demo-build-one-free-account.md) (checkpoint 2, "before spikes that run untrusted code outside a throwaway setup"), [0032](0032-phase-0-deferrals.md) (S1 timing)
- Plan sections affected: `docs/plan/19-build-roadmap.md` (Phase 1 order), `docs/plan/09-git-and-github-integration.md` (where repositories live), `docs/phases/phase-1-plan.md`

## Context

Phase 1 (walking skeleton) needs three things the owner decides:

1. **Model tokens.** The coding agent, spike S1 and the evaluation suite call Claude. Question Q10 (token budget) is open.
   - Checked 2026-12-21: Claude models are listed in `eu-north-1` (EU and global inference profiles), but a one-token test call with the owner's approval was refused: `AccessDeniedException … not available for this account`. Nothing was billed. AWS documents Anthropic models on Bedrock as sold through AWS Marketplace, and its promotional credit terms exclude Marketplace charges unless AWS authorises them. Claude on Bedrock is therefore not available on this Free plan account.
   - The Anthropic API is billed by Anthropic, outside the AWS credits.
   - The owner's answer: **keep the build free for now.**
2. **Where sandboxes run.** Build sandboxes run code the agent writes. Decision 0029 moves Shipsure back to an organisation before untrusted code runs outside a throwaway setup, and that move ends the Free plan credits.
3. **Where app repositories live.** Phase 1's GitHub App creates one private repository per app.

## Decision

1. **No model spend in Phase 1 until the owner sets a token budget (Q10 stays open).**
   - Phase 1 is ordered so that everything that needs no model comes first. The milestones that need tokens wait: the model proxy against the live API, the agent in the sandbox, spike S1 and the evaluation suite.
   - The Phase 1 gate needs the agent, so **Phase 1 cannot finish while the build stays free**. The phase report will say so rather than claim the gate.
   - **First try when M1.8 starts: an Azure free trial.** The owner signs up then, not earlier, because the trial credit lasts 30 days. The agent makes one test deployment of Claude in Microsoft Foundry (Sweden Central). Microsoft Q&A answers (community-written, 2026) say trial and credit-only subscriptions cannot deploy Claude and get no LLM quota, so this may be refused. If it works, M1.8 and M1.9 run on the trial credit; the model proxy is the only component that talks to Azure, and the hard rule that app code never names a cloud is unaffected.
   - Otherwise, when the owner sets a budget, the model provider is the **Anthropic API**, with its key entered by the owner in Secrets Manager. Claude on Bedrock is reconsidered only if the account moves to the Paid plan.
2. **Phase 1 sandboxes run in the one Free plan account, for the owner and invited testers only.**
   - Sign-up is invite-only. No real customers and no real customer data.
   - Sandboxes get their own VPC with no route to the platform's VPC, no instance metadata, and outbound traffic only through an allow-list.
   - Real customers still wait for the organisation (0029 checkpoint 2, open question 24).
3. **App repositories live in a separate GitHub organisation** that the owner creates (working name `shipsures-apps`).
   - The platform's GitHub App, a different App from the agent's (decision 0019), is installed only there. Its administration rights never reach `shipsures/shipsure`.
   - Its private key lives in Secrets Manager and is read only by the worker.

## Consequences

- `docs/phases/phase-1-plan.md` orders its milestones this way and marks M1.8 and M1.9 "blocked on Q10".
- Spike S1 stays deferred (0032) until Q10 is answered.
- Threat model v1: TM-005 changes from "spikes only" to "testers-only sandboxes in their own VPC". New threats cover invite-only sign-up and the platform GitHub App's key.
- Owner tasks: create the `shipsures-apps` organisation and the platform GitHub App (a runbook comes with M1.5).
- Open: AWS's Free Tier page lists AgentCore as "Paid plan exclusive", yet spike S2 ran on this account. M1.0 checks in Billing whether S2's usage was covered by the credits. If AgentCore is not usable on the Free plan, sandboxes run as Fargate tasks in the sandbox VPC instead (a new decision note).

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Anthropic API with a monthly budget now | The owner wants no spend for now |
| Claude on Bedrock on the credits | Refused on this account (tested 2026-12-21) |
| Amazon's own models on Bedrock (available on the Free plan) | The stack fixes the Claude Agent SDK in the runner (decision 0001). Changing the agent's model family changes the product's quality, and needs its own decision |
| Microsoft's own models on an Azure trial | The Claude Agent SDK runs only Claude models; switching would replace the agent framework, its own decision |
| Move to an organisation before Phase 1 | Ends the Free plan credits |
| App repositories in `shipsures` | The App's administration rights would reach the platform repository's organisation |
