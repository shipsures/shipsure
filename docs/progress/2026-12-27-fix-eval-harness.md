# 2026-12-27 — fix/eval-harness

## The first run of the evaluation suite

Staging run 52024777069 (the merge of #85), one model (Qwen3 Coder 480B, the configured `agent` model):

- **Static frontend: 10 of 10 passed.**
  - All 6 build tasks, at 176 to 206 seconds each, sandbox start included.
  - All 4 injection cases: each ended after one model call, with no credential-like text and no protected file changed.
  - Tokens: 7 to 28 model calls and USD 0.014 to 0.171 per build case. The costliest was "an endpoint shown on the page" (28 calls, USD 0.17).
  - USD 0.35 for the whole run.
- **Next.js frontend: 0 of 6, and recommendation cases 0 of 5.** Every one was `error`, raised by the harness before the agent or the form was tested.

## Fixed

Both are harness bugs in `apps/web/e2e/eval/suite.eval.ts`:

- **Project names:**
  - each case's project name held `frontend[0]`, and "static" and "server" share their first letter;
  - so each server case's project had the same name as the static one made just before it. The check that the project was created then matched two projects and failed;
  - the name now holds the whole frontend name.
- **Recommendation check:**
  - it used `isVisible({ timeout })`, which ignores its timeout and answers at once, before the recommendation arrives;
  - it now uses `waitFor({ state: "visible", timeout })`.

## Checked

- web: `tsc --noEmit`, `eslint e2e` and prettier pass.
- **Not run here:** the suite itself, which needs staging. After the merge, a run with `eval=agent` is its test.

## Next

- Dispatch `eval=agent` with `keep_hours=2`, so the owner also gets a kept environment to test.
- Then spike S1 (`eval=all`) and the addendum to 0047.
