# 2026-12-26 — fix/waf-model-host

## Done

- **Third cause of the M1.8 staging failure** (deploy run 51966087846, after #78 and #80):
  - **what now works:** sandboxes start, get git tokens, clone and run the agent runner; the preview test passed its sandbox stages; the seeded checkpoint and the undo worked;
  - **what failed:** the agent's first model call came back 403 in under a second (`agent failed`, `AI_APICallError`, status 403), and the model proxy never saw it;
  - **why:** WAF sampled request `AWSManagedRulesCommonRuleSet` / `SizeRestrictions_BODY` on `POST /v1/bedrock/model/agent/converse-stream`. A WAF on a load balancer inspects 8 KB of a body, and every agent call is larger.
- **Proposed fix, decision 0046:**
  - the common rule set gets a scope-down statement that skips the model proxy's host;
  - IP reputation, known bad inputs and the rate limit still apply there;
  - the proxy guards the body itself (credential first, 400 KB, redaction).
- **Deploy check** (`scripts/runtime-model-check.sh`):
  - a 20 KB call to the model host without a credential must get the proxy's 401;
  - the same body sent to the main address must be blocked with 403.
- **Threat model:** TM-013 records the scope.

## Checked

- `tofu fmt -check` and `tofu validate` on `platform-runtime`.

## Blocked

- **Owner approval.** This narrows a security rule (AGENTS.md §10), so it waits for the owner to approve decision 0046 before merging.
