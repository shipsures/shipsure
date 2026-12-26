# 2026-12-26 — fix/eval-agent-model-var

## Done

- **The first `eval=agent` run (52000583702) stopped before its first case:** `tofu apply -var agent_model=…` failed with "Value for undeclared variable". The variable lived only in the `platform-runtime` module; the root layer `infra/platform/runtime` never declared it, and the restore step failed the same way.
- **Fix:**
  - the root layer declares `agent_model` (default null) and passes it to the module;
  - the module's `agent_model` is `nullable = false`, so null keeps the one default (Qwen3 Coder 480B). The default and its allowed list stay in one place.
- **What the failed run left:** the deploy, its checks and the four browser tests passed. Because the restore step failed, the environment's expiry stayed at the six-hour eval value (06:36 UTC on 2026-12-27), so the reaper removes it then.

## Checked

- `tofu fmt` and `tofu validate` pass on the root runtime layer.
- **Not run:** the suite itself. The next `eval=agent` deploy is its test.

## Next

- A staging deploy with `eval=agent` and `keep_hours=2`, then spike S1 (`eval=all`).
