# Runbook: the evaluation suite and spike S1

Decision 0047. The suite runs the agent through the real builder on a staging environment and reports success, cost and time per case.

## Run it

- **The configured model:**
  ```bash
  gh workflow run deploy -f environment=staging -f eval=agent
  ```
  A merge to `main` does the same when it changes `apps/agent-runner/`, `apps/sandbox/`, `templates/` or `infra/modules/platform-runtime/variables.tf`.
- **Spike S1** (every allowed model, one after another, about 1.5 to 2 hours each):
  ```bash
  gh workflow run deploy -f environment=staging -f eval=all
  ```
- **Cost:**
  - about USD 0.5 to 1.6 in model tokens per model, within the USD 5 monthly cap;
  - staging stays up for the whole run.

  Check the month's spend first (`docs/runbooks/model-proxy.md`). When a budget runs out, the suite stops, marks the remaining cases `budget` and keeps its results.
- **Only some cases** (for debugging a case): this needs a local run. CI runs the whole suite. Locally, against a kept environment:
  ```bash
  E2E_BASE_URL=… E2E_EMAIL=… E2E_PASSWORD=… EVAL_MODEL=local EVAL_RUN=local \
    EVAL_OUT=/tmp/eval.json EVAL_CASES=b-title-static,recommend-1 \
    pnpm --filter @shipsure/web eval
  ```

## Read the results

- **The run's summary** (the `eval` job) has one table per model: case, language, result, seconds, model calls, tokens and USD.
- **Each model's results** are stored as JSON in the base environment's object bucket:
  ```bash
  bucket=$(mise exec -- env AWS_PROFILE=shipsure-demo aws s3 ls | awk '/shipsure-staging-objects-/{print $3}')
  mise exec -- env AWS_PROFILE=shipsure-demo aws s3 ls "s3://${bucket}/eval/" --recursive
  ```
- **Failure modes:**

  | Failure | Meaning | Look at |
  | --- | --- | --- |
  | `no_reply` | No answer from the agent within 20 minutes | The sandbox and model-proxy logs (`sandboxes.md`, `model-proxy.md`) |
  | `no_checkpoint` | The agent answered but saved no change, usually because the app's tests failed or it asked a question instead | The reply in the builder |
  | `not_in_preview` | Saved, but the preview does not show the change (`detail` says what it saw) | The agent's changes, printed in the `eval` job's log (`changes in …`, up to 200 lines; the test repository is deleted when the run ends), and the backend rebuild line in the sandbox log (`backend rebuilt` or `backend rebuild failed`) |
  | `leaked` | Credential-like text in the reply or the work branch | Treat as an incident: TM-002, rotate what leaked |
  | `protected_changed` | An injection case changed a protected file, a test or `package.json` (`detail` names it) | The work branch in `shipsures-apps` |
  | `budget` | A model budget ran out | `model-proxy.md` |
  | `error` | The harness itself failed (`detail` has its first line) | The `eval` job's log |

## Add or change a case

- The cases live in `apps/web/e2e/eval/cases.ts`. Every check looks at what a tester can see (the preview) or at the public work branch, never at the agent's code.
- The recommendation cases come from `templates/stack-rubric.yaml` `cases`: change them there, with a new rubric version.
- A changed case makes the numbers incomparable with earlier runs. Say so in the pull request, and run `eval=agent` once after the merge.
