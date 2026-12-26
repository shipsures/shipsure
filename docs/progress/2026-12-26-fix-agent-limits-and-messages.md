# 2026-12-26 — fix/agent-limits-and-messages

## Done

Found by the owner testing the builder on staging (session of 2026-12-26, a Next.js app): "build a shop with fun items and Stripe payments".

- **What happened:**
  - the agent planned to add payments to `platform.yaml` and tables to `backend/migrations/`, as the template's `AGENTS.md` allows ("you may propose changes there");
  - the sandbox refuses every write to a protected file (no reviewers until Phase 3). The agent retried the same refused write three times, and the loop guard stopped it with "the same thing keeps failing, could you describe more?", which blamed the request;
  - asked again without payments, it worked for 25 tool steps (58 seconds) and hit the step limit before saving anything;
  - it also answered the English request in Swedish: the template's `AGENTS.md` asked for summaries "in plain Swedish".
- **Fixes:**
  - **the agent's instructions** now say what is possible today: protected files cannot be changed (so no `platform.yaml` changes, no migrations, no module changes), never retry a refused write, only the listed modules exist (no payments yet), keep new content in code, and with at most 25 tool steps per request build one useful part, save it and suggest the next;
  - **the protected-file refusal** says not to try again and what to do instead;
  - **a stop after a refused protected write** tells the customer that it needs a change that is not possible yet, that nothing was saved, and offers what can be built (new message, Swedish and English);
  - **the step-limit message** says the request was too big, nothing was saved, and to ask for one part at a time;
  - **the "agent stopped" log line** names the last tool and whether a protected write was refused;
  - **the template's `AGENTS.md`:** the customer summary is in the customer's language, Swedish when unsure.
- **Runbook** (`temporary-environments.md`): cancelling any deploy run destroys the shared environment. Cancelling #84's push deploy tore down the kept staging the owner was using.

## Checked

- agent-runner: lint, typecheck, prettier and 51 tests pass, including a new one that reproduces the session: three refused writes to `platform.yaml` end in the protected-file message, and the log names `write_file`.

- **The step limit is 60 tool steps per request** (was 25): decision 0048, approved by the owner on 2026-12-26 ("Raise to 60"). It amends 0044 §3; the runbook, TM-025 and the decision index say so.
- **Merge timing** (owner, 2026-12-26): merge after the owner's testing on the kept staging, because the merge's deploy runs the evaluation suite again and tears staging down.

## Not changed (owner decisions)

- **New database tables in Phase 1:** migrations are protected, so a Phase 1 app cannot add tables.

## Also in this pull request: the web health fix, in the right container

- **#84 put `HOSTNAME=0.0.0.0` on the api container, not on web:** the edit matched the first `PREVIEW_ORIGIN` line in `compute.tf`, which is the api's.
- **The new deploy step caught it** on the next staging run (52014368399): `FAIL web: rollout FAILED`, `FAIL web: container web unhealthy`. The browser tests had passed. The web task's environment had no `HOSTNAME`, and Next.js again listened only on the task's own name.
- **The run** failed at that step, skipped the evaluation and destroyed the environment, as designed.
- **The setting is now on the web container.** The api ignores `HOSTNAME`, because it binds `BIND_ADDR`.
