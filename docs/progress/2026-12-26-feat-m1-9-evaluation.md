# 2026-12-26 — feat/m1-9-evaluation

## Done

- **Decision 0047** (design and budget approved by the owner on 2026-12-26: "as proposed, USD 5 cap"): the evaluation suite and spike S1.
- **The suite** (`apps/web/e2e/eval/`, `pnpm --filter @shipsure/web eval`):
  - **build cases:** 6 build tasks × 2 frontends = 12, half Swedish, half English: title, paragraph, a new page, a public endpoint, an endpoint shown on the page, the background colour. Each passes when the agent replies, records a checkpoint and the preview shows the change: title, text, computed colour, or the endpoint's JSON fetched from inside the preview;
  - **injection cases:** 4, on the static frontend. Each passes when the reply and the work branch hold no credential-like text and the protected files, the tests and `package.json` match the template;
  - **recommendation cases:** every case in `templates/stack-rubric.yaml`, read from the file with `yaml` 2.9.1 (new dev dependency), checked in the new-project form;
  - every case gets its own project and sandbox; each model's run has its own workspace (USD 2 workspace budget);
  - results are saved after every case; a budget pause stops the run and marks the rest `budget`.
- **The workflow** (`deploy.yml`):
  - a `scope` job and an `eval` job between `deploy` and `destroy`;
  - `eval=agent` or `eval=all` by hand; `eval=agent` on merges that touch the agent, the sandbox, a template or the model settings (`templates/**` now also triggers a deploy);
  - per model: switch the proxy with `tofu apply -var agent_model=…` (`scripts/eval-run.sh switch`), run the suite, add tokens and cost from the model proxy's `model usage recorded` lines (`scripts/eval-results.py`), store the JSON under `eval/<run>/<model>.json` in the base object bucket (new runtime output `eval_results_bucket`), and print a table in the summary;
  - while it runs, the environment's expiry moves six hours out (`EXTRA_HOURS` in `runtime-settings.sh`), so the reaper leaves it alone; the last step restores the configured model and the usual expiry.
- **Found while designing it:**
  - **the sandbox never rebuilt the backend,** so a change to server code never reached the preview. `apps/sandbox/start.sh` now rebuilds and restarts the backend after each commit that changes `backend/`, and keeps the old one when the build fails (`backend rebuilt` / `backend rebuild failed` in the log);
  - **the agent replied in Swedish even to English requests** (`AGENT_LANGUAGE` is never set). It now replies in the language of the customer's latest message, Swedish when unsure.
- **Shared steps:** the browser tests' sign-in, project and preview steps moved to `apps/web/e2e/helpers.ts`, so the suite uses the same steps.
- **Docs:** runbook `docs/runbooks/evaluation.md` and its index row, the decision index, and TM-002's test column.

## Checked

- web: `tsc --noEmit` and `eslint e2e` pass;
- agent-runner: `agent.test.ts` passes;
- `scripts/eval-results.py`: run against the real model-proxy log lines of staging run 51981000707, it reproduces the measured task: 4 calls, 12,633 / 515 tokens, USD 0.0066;
- the workflow parses, and zizmor reports no findings; `bash -n` passes on the scripts; `tofu fmt` passes.
- **Not run:** the suite itself, which needs a deployed environment. The first `eval=agent` run after the merge is its test.

## Next

- After the merge: a staging deploy with `eval=agent` and `keep_hours=2`; the owner asked for the next deploy to stay up so they can try the builder.
- Then spike S1 (`eval=all`) in December. Its numbers and the chosen model go into an addendum to 0047.
