# 0046. The WAF's body rules skip the model proxy's host

- Status: Accepted (approved by the owner 2026-12-26, PR #81; staging acceptance run 51981000707)
- Date: 2026-12-26
- Deciders: owner (approved in the session, 2026-12-26)
- Amends: [0045](0045-model-proxy.md) (the model proxy behind its own CloudFront address and the shared load balancer)

## Context

- **Where it showed up:** the M1.8 staging run 51966087846.
- **What worked:** sandboxes started, cloned their branch and ran the agent runner, and the seeded checkpoint and the undo both worked.
- **What failed:** the agent's first model call came back 403 in under a second, and the model proxy never saw it.
- **Why:** the load balancer's WAF blocked it with `AWSManagedRulesCommonRuleSet` / `SizeRestrictions_BODY` (WAF sampled requests: `POST /v1/bedrock/model/agent/converse-stream` on the model host).
- **This will always happen without a change.** On a load balancer the WAF inspects at most 8 KB of a body, and `SizeRestrictions_BODY` blocks anything larger. A coding agent's request carries the system prompt, the tool definitions and the files it has read, so it is always larger.
- **The other body rules would block it too.** The same rule set's `CrossSiteScripting_BODY`, `GenericLFI_BODY` and similar rules match HTML, JavaScript and paths, and a coding agent sends those in every task. Keeping them on the model host would refuse ordinary work at random.
- **The proxy already guards these bodies itself** (0045):
  - it refuses a request without a valid session credential before it reads the body;
  - it caps text at 400 KB and output at 8,192 tokens;
  - it redacts keys, and refuses images, documents, video and cache points;
  - budgets fail closed.

## Decision

1. **Scope.** `AWSManagedRulesCommonRuleSet` gets a scope-down statement: it applies to every request whose `Host` is not the model proxy's CloudFront address (`infra/modules/platform-runtime/edge.tf`).
2. **What still applies to the model host:**
   - the IP reputation list;
   - the known-bad-inputs rule set (Log4j and similar);
   - the per-address rate limit;
   - CloudFront's own limits.
   The model proxy's checks above apply as before.
3. **Every other host keeps the whole rule set:** the web app, the API and the main address.
4. **The deploy proves both halves** (`scripts/runtime-model-check.sh`):
   - a 20 KB call to the model host without a credential gets the proxy's 401, not the WAF's 403;
   - the same body sent to the main address is blocked with 403.

## Consequences

- **The model host is still guarded,** by the proxy and the remaining WAF rules. A request that the common rule set would have blocked reaches the proxy only with a valid session credential, and it costs at most what the session's budget allows.
- **The Host header can't be used to get round the rule set.** The load balancer forwards to the model proxy only when `Host` is the model address (listener rule priority 5). So a request that claims the model host to skip the common rule set can only reach the model proxy, which demands a credential.
- **Threat model:** TM-013 (flooding the API or web app) records the scope and the deploy check.

*(Amended by [0050](0050-long-chat-messages.md): the 8 KB body rule also skips a builder session's chat messages.)*
