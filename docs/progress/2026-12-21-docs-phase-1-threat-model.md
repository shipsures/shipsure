# Phase 1 planning: threat model v1, decision 0033, phase-1-plan

- **Owner answers (2026-12-21):**
  - keep the build free for now (Q10 stays open);
  - Phase 1 sandboxes in the one account, testers only;
  - app repositories in a separate GitHub organisation.

  Recorded in decision 0033 (Proposed).
- **Model access checks:**
  - Claude on Bedrock: a one-call test with the owner's approval was refused (`AccessDeniedException … not available for this account`); nothing was billed.
  - Azure and Google Cloud trials: Claude is reportedly not deployable on Azure trials, and Google's trial credit excludes its AI platform for sign-ups from 2026-11-16.
  - The owner then chose a **model-neutral agent** ("why does it have to be Claude?"). One test call each (owner-approved, under 500 tokens in total):
    - **answer in `eu-north-1`:** Qwen3 Coder 480B/30B, Devstral 2, DeepSeek V3.2, GLM-5, Kimi K2.5, MiniMax M2.5, gpt-oss-120b, Nova Pro, Nova 2 Lite;
    - **refused:** GPT-5.5, Grok 4.7, GLM-5.4;
    - **timed out:** Nemotron.

    Billing check tomorrow (should be on the credits).
- **Costs so far** (Cost Explorer, 2026-12-19 to 12-21): about USD 2.7 of usage, all offset by credits. AgentCore (spike S2) does not show yet. M1.0 checks it, because AWS's Free Tier page lists AgentCore as "Paid plan exclusive".
- **Threat model v1:**
  - new boundary B13 (sandbox egress) and threats TM-047 to TM-054;
  - TM-005, TM-011, TM-015 and TM-025 updated;
  - stale Phase 0 statuses refreshed (TM-019, 020, 021, 031, 032, 033, 035, 038, 039, 044).
- **Plan changes:**
  - `docs/phases/phase-1-plan.md`: M1.0 to M1.10. The agent uses Bedrock models on the credits with a USD 5/month hard cap to start; M1.9 compares at least three models and picks one;
  - `AGENTS.md` §4, `apps/README.md`, plan sections 04 and 08 amended: the Claude Agent SDK default is replaced by a model-neutral framework (0033);
  - Amended lines in plan sections 09 and 19;
  - roadmap: Phase 1 plan proposed.
- **Next:** the owner reviews and approves the plan and 0033, or asks for changes. Then M1.0.
- **Still open:** root MFA (owner).
