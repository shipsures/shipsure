# 2026-12-27 — fix/agent-announced-work

## What happened

The owner tested the builder on staging: "build a small shop with Stripe integration", then a follow-up with details.

- **Both replies only announced the work** ("Let me first check what files currently exist…"). No file was read and nothing was built.
- **The logs show why:**
  - each request made one model call, answered in text only, in 0 to 2 seconds (`request handled`, outcome `answered`);
  - the agent took text without a tool call as the final reply, so the turn ended there.
- The first reply also explained correctly that payments are not available yet (decision 0048's instructions).

## Fixed (`apps/agent-runner/src/agent.ts`)

- **The instructions:** every request ends with a tool, `finish_change` or `reply_to_customer`. Never only say what you are about to do.
- **A reply that only announces work is sent back to the model:**
  - when the model answers in text that is not a question, the runner adds a note from the platform ("You replied without doing the work…") and lets the model continue;
  - at most twice (`MAX_NUDGES`); after that, or for a question, the text is the reply;
  - the tool steps count against the same 60-step limit;
  - the log line is `agent nudged`.
- **Tests:** two new ones, the nudged agent doing the work and the reply after two nudges. 53 tests pass.

## Also seen in the logs (not changed here)

- **The Next.js development server refuses live updates from the preview address** (`allowedDevOrigins`). The preview does not refresh by itself after a change; the reload button works. A template change for a later pull request.
- **Pictures from the web** ("find some nice pictures of watches") cannot be fetched: the sandbox reaches only the allow-listed hosts (0041).

## Checked

- agent-runner: `tsc --noEmit`, eslint, prettier, 53 tests pass.
- **Not run here:** the agent against a real model. This merge changes the agent, so its deploy runs `eval=agent`.
