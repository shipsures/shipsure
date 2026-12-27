# 0051. Agent answers stay under the 60-second idle limit

- Status: Accepted (owner, 2026-12-27: asked for the failure the assistant reported ("Något gick fel …") to be fixed)
- Date: 2026-12-27
- Deciders: owner
- Amends: [0045](0045-model-proxy.md) (output tokens per request, 8,192)

## Context

- **The owner's webshop request failed** (session `…g3mjqh`, 2026-12-27 18:05). The runner logged `agent failed` with a `TypeError` 63 seconds into a model call. The proxy then recorded that call at 8,192 output tokens after 92 seconds.
- **Bedrock sends a tool call in one piece.** A direct measurement with Qwen3 Coder (2026-12-27) showed nothing between the tool block's start and its end: 4,000 tokens of a file arrived as one event after 16 seconds.
- **The hops drop a silent connection.** CloudFront (`origin_read_timeout`) and the load balancer (`idle_timeout`) both close a connection after 60 seconds without a byte. CloudFront allows more only after a quota request.
- **The model's speed on staging** was 90 to 120 output tokens a second. So an answer over about 5,000 tokens could be lost. The same `TypeError` ended the owner's earlier session `…nhjz5q`, which [#90](https://github.com/shipsures/shipsure/pull/90) had put down to cut-off answers alone.

## Decision

1. **At most 4,096 output tokens per model answer,** in the runner (`MAX_OUTPUT_TOKENS`) and at the proxy (`MAX_OUTPUT_TOKENS`, `infra/modules/platform-runtime/compute.tf`). That is at most about 46 seconds at the slowest measured speed.
2. **The agent's instructions** ask for files of at most about 250 lines and say that an answer over about 4,000 tokens is cut off. *(Amended by [0053](0053-agent-edits-files-in-parts.md): existing files are changed with `edit_file`, long files are written in parts.)*
3. **A dropped connection is not the end of the request.** The runner goes back to the model with the cut-off note, at most twice per request, as for an answer cut off at the limit. The work earlier tools wrote stays.

## Consequences

- **More model calls for a big request,** but each one is smaller, and the budgets (0045) are unchanged.
- **A longer limit later** needs a CloudFront quota increase (up to 180 seconds) and a longer load balancer idle timeout. That is the owner's call: a quota request.
