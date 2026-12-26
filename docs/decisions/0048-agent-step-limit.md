# 0048. The agent's step limit: 60 tool steps per request

- Status: Accepted (owner, 2026-12-26: "Raise to 60")
- Date: 2026-12-26
- Deciders: owner
- Amends: [0044](0044-agent-framework-ai-sdk.md) §3, loop detection (25 tool steps per request)

## Context

- **What the owner's test showed** (staging, 2026-12-26): a request for a shop page on a Next.js app used all 25 tool steps in 58 seconds and saved nothing.
- **Every tool call is a step:** listing, reading, writing, building and testing. The measured title change took 4 steps. A page with an endpoint and tests needs roughly 30 to 60: read the template, write the page, the component, the endpoint and its test, build, test, fix, test again.
- **The other guards stand on their own:** the same tool call three times in a row, the same failing test three times, the per-request output limit (8,192 tokens per model call), and the budgets (USD 1 per session, USD 2 per workspace a month, USD 5 for the platform a month, all failing closed in the model proxy, decision 0045).

## Decision

- **The step limit is 60 tool steps per request** (`MAX_STEPS` in `apps/agent-runner/src/loop.ts`).
- The agent is told the limit and to save one useful part with a checkpoint when a request is larger (PR #85).

## Consequences

- **Cost of a request that uses all 60 steps:** the input grows with every step (the owner's 25 steps reached 16,000 input tokens). At about 12,000 input tokens per step on average, that is about 720,000 input tokens, or about USD 0.35 at Qwen3 Coder's price (USD 0.45 per million), plus output. That fits inside the USD 1 session budget, which still stops a session that keeps going.
- **A stuck agent costs more before it stops,** unless it repeats itself, which the other guards catch sooner.
- **The evaluation suite** measures the effect: steps are visible as model calls per case.
