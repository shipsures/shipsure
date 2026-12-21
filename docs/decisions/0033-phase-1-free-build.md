# 0033. Phase 1 on the Free plan: a model-neutral agent on Bedrock, testers-only sandboxes, app repositories in their own organisation

- Status: Proposed (owner's answers in the session of 2026-12-21; accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends:
  - [0001](0001-platform-stack.md): the "Coding agent" default, which was the Claude Agent SDK;
  - [0029](0029-demo-build-one-free-account.md): checkpoint 2, "before spikes that run untrusted code outside a throwaway setup";
  - [0032](0032-phase-0-deferrals.md): S1 timing and scope.
- Departs from: `docs/BRIEF.md` stack table, "Coding agent: Claude Agent SDK …" (a default the owner may change by decision note).
- Plan sections affected:
  - `docs/plan/04-technology-choices.md` and `docs/plan/08-builder-chat-agent-and-build-sandbox.md` (the agent and the model proxy);
  - `docs/plan/09-git-and-github-integration.md` (where repositories live);
  - `docs/plan/19-build-roadmap.md` (Phase 1);
  - `docs/phases/phase-1-plan.md`.

## Context

Phase 1 (walking skeleton) needs three things the owner decides.

### 1. Which model the agent uses, and who pays for it

The brief's default is the Claude Agent SDK, which runs only Claude models. The owner wants the build to stay free for now. Checked on 2026-12-21:

- **Claude on Bedrock is refused on this account.**
  - A one-call test, made with the owner's approval, was refused: `AccessDeniedException … not available for this account`. Nothing was billed.
  - AWS sells Anthropic models on Bedrock through AWS Marketplace, and its promotional credit terms exclude Marketplace charges unless AWS authorises them.
- **The Anthropic API** is billed by Anthropic, outside the AWS credits.
- **Azure and Google Cloud trials:**
  - Microsoft Q&A answers (community-written) say Azure trial subscriptions cannot deploy Claude.
  - Google's free-program page says trial credit for sign-ups from 16 November 2026 does not cover the Gemini platform (formerly Vertex AI), where Claude is served.
- **Many other models answer on this account,** in `eu-north-1` on demand. One test call each, with the owner's approval; all calls together under 500 tokens:
  - Qwen3 Coder 480B and 30B;
  - Mistral Devstral 2;
  - DeepSeek V3.2;
  - GLM-5;
  - Kimi K2.5;
  - MiniMax M2.5;
  - OpenAI gpt-oss-120b;
  - Amazon Nova Pro and Nova 2 Lite.

  Refused: OpenAI GPT-5.5, xAI Grok 4.7 and GLM-5.4 (all through global profiles). AWS lists these providers' models as not sold through Marketplace, so they should be billed against the credits; Billing confirms this the next day.

### 2. Where sandboxes run

Build sandboxes run code the agent writes. Decision 0029 moves Shipsure back to an organisation before untrusted code runs outside a throwaway setup, and that move ends the Free plan credits.

### 3. Where app repositories live

Phase 1's GitHub App creates one private repository per app.

## Decision

1. **The agent is model-neutral. In Phase 1 it uses models on Amazon Bedrock, paid by the AWS credits.**
   - **The runner.**
     - `apps/agent-runner` stays TypeScript and runs only inside sandboxes.
     - It uses an agent framework that is not tied to one model vendor, chosen in its own decision note at the start of M1.8. Criteria: maintained, supports Bedrock, tool use and streaming, open licence.
     - The Claude Agent SDK is no longer the default.
   - **The model proxy.**
     - The model is a setting in the platform's model proxy, never in the runner or app code.
     - The proxy calls Bedrock with its own IAM role through `crates/providers/aws`. There is no model API key.
     - Switching to Claude later, through Bedrock on a paid plan or the Anthropic API, is a configuration change plus an evaluation run.
   - **Data location.** Only models served in `eu-north-1` (on demand or through an `eu.` profile) are used for customer content (decision 0012). `global.` profiles are not used.
   - **Choosing the model.**
     - The evaluation suite picks the model. It runs the same Swedish and English build tasks against at least three candidates and reports success rate, cost and time.
     - Starting candidates: Qwen3 Coder 480B, Mistral Devstral 2, and one of GLM-5, DeepSeek V3.2 or Kimi K2.5.
     - The choice and its numbers go in a decision note and the Phase 1 report.
   - **Spend.**
     - The proxy meters tokens per session and stops hard at a monthly cap in USD, within the AWS budget (decision 0029, USD 15 a month in total).
     - The cap starts at USD 5 a month, and the owner can change it.
     - Model spend shows in the AWS budget alerts like any other usage.
   - **Q10 is answered:** model spend comes from the AWS credits, capped as above. A separate Claude budget is needed only if the owner later chooses Claude.
2. **Phase 1 sandboxes run in the one Free plan account, for the owner and invited testers only.**
   - Sign-up is invite-only. No real customers and no real customer data.
   - Sandboxes get their own VPC with no route to the platform's VPC, no instance metadata, and outbound traffic only through an allow-list.
   - Real customers still wait for the organisation (0029 checkpoint 2, open question 24).
3. **App repositories live in a separate GitHub organisation** that the owner creates (working name `shipsures-apps`).
   - The platform's GitHub App, a different App from the agent's (decision 0019), is installed only there. Its administration rights never reach `shipsures/shipsure`.
   - Its private key lives in Secrets Manager and is read only by the worker.

## Consequences

- **Phase 1 can reach its gate on the AWS credits.** `docs/phases/phase-1-plan.md` no longer has blocked milestones.
- **Spike S1** runs in M1.9 as a model comparison rather than a Claude-only measure.
- **Risk:** open models may complete fewer build tasks than Claude, above all in Swedish. The evaluation suite measures this, and the Phase 1 report states the numbers. If no candidate meets the gate, the owner decides between a paid Claude option and a narrower first product.
- **Threat model v1:**
  - TM-015 changes from "model key exposure" to "model proxy abuse": there is no key, and the proxy's IAM role may invoke only the allowed models;
  - TM-005 changes from "spikes only" to "testers-only sandboxes in their own VPC";
  - new threats cover invite-only sign-up and the platform GitHub App's key.
- **`AGENTS.md` §4** stack line is updated to point here.
- **Owner tasks:** create the `shipsures-apps` organisation and the platform GitHub App (a runbook comes with M1.5).
- **Open:** AWS's Free Tier page lists AgentCore as "Paid plan exclusive", yet spike S2 ran on this account.
  - M1.0 checks in Billing whether S2's usage was covered by the credits.
  - If AgentCore is not usable on the Free plan, sandboxes run as Fargate tasks in the sandbox VPC instead (a new decision note).

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Claude via the Anthropic API with a monthly budget now | The owner wants no spend for now; it stays the upgrade path |
| Claude on Bedrock on the credits | Refused on this account (tested 2026-12-21) |
| Claude on an Azure or Google Cloud trial | Trials reportedly cannot deploy Claude (Azure), and Google's trial credit excludes the platform Claude runs on for new sign-ups |
| Wait with the agent until there is a Claude budget | Phase 1 could not reach its gate; the owner prefers to build on what is free |
| `global.` profiles (for example Kimi K3) | Requests may be processed outside the EU |
| Move to an organisation before Phase 1 | Ends the Free plan credits |
| App repositories in `shipsures` | The App's administration rights would reach the platform repository's organisation |
