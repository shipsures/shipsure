# 0052. The builder shows what the agent is doing

- Status: Accepted (owner, 2026-12-27: "make it so the app gives some feedback and actually shows that its working")
- Date: 2026-12-27
- Deciders: owner
- Amends: [0043](0043-builder-chat-checkpoints-and-undo.md) (live updates by server-sent events), [0045](0045-model-proxy.md) (the model proxy's session routes)

## Context

- **A request takes from seconds to several minutes.** The owner's webshop request (2026-12-27) made 18 model calls in four minutes. Until the reply arrived, the builder showed nothing at all, so the owner had to ask whether the agent was stuck.
- **A spinner alone does not say whether the agent is alive.** The runner knows what it is doing at every step: reading the app, writing files, running checks, saving.
- **Customers never see code or cloud terms** (hard rule 12), so the builder may show only plain-language steps, never file names or commands.

## Decision

1. **Five fixed kinds:** `thinking`, `reading`, `changing`, `checking`, `saving`.
   - The runner reports `thinking` when it starts on a message, and then the kind of each tool call (`apps/agent-runner/src/tools.ts`), plus `saving` before a checkpoint is committed.
   - An unchanged kind is sent again at most every 20 seconds, so the builder can see that the agent is still alive.
   - A lost update never holds up or fails the agent.
2. **The model proxy route `POST /v1/session/activity`** takes only one of the five kinds (400 otherwise), with the session's credential (401 otherwise, or once the session has stopped).
3. **Storage:** two nullable columns on `builder_sessions` (`activity`, `activity_at`; migration `0011`), with a check constraint holding the same list. The agent's reply clears them.
4. **The builder's event stream** sends an `activity` event (`{kind, since}`, or `{kind: null}` when the agent is not working on a request).
5. **The builder shows:**
   - a working line while a customer message has no reply yet, with the time since it was sent and the current step in plain language;
   - after 3 minutes without an update, the line falls back to a generic "still working".

## Consequences

- **The agent can change only a fixed word** on its own session, never free text, so nothing the model writes reaches the builder this way (TM-002). Another session's activity cannot be set: the route uses the credential's session and workspace under row-level security (TM-015).
- **One small write per step,** at most about one every few seconds while the agent works. This is negligible next to the model calls.
