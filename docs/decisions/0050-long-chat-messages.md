# 0050. Chat messages up to 16,000 characters, past the WAF's 8 KB body rule

- Status: Accepted (owner, 2026-12-27: "16,000 chars + exempt chat")
- Date: 2026-12-27
- Deciders: owner
- Amends: [0043](0043-builder-chat-checkpoints-and-undo.md) (chat messages at most 4,000 characters); narrows the WAF body rule of [0030](0030-account-limited-to-eu-north-1.md), as [0046](0046-waf-scope-for-the-model-proxy.md) did for the model host

## Context

- **The owner's request did not fit.** A full brief for a webshop (STYLIEN) was about 9,000 characters; the builder accepted 4,000 (`MAX_MESSAGE_CHARS`, the box's `maxLength`).
- **Raising the limit alone would not work.** The common rule set's `SizeRestrictions_BODY` blocks any body over 8 KB on the main address. Both hops of a chat message cross it: the browser's server action to the builder page, and the web app's call to the API.
- **What still guards a long message:**
  - the API's own 64 KB body limit;
  - the 16,000-character check;
  - the refusal of key-like text before storing it (0043);
  - a signed-in session with access to the builder session;
  - every other WAF rule, which still inspects the first 8 KB, the most the WAF reads on a load balancer.

## Decision

1. **The limit is 16,000 characters,** in the API (`MAX_MESSAGE_CHARS`), the builder's text box and the error messages.
2. **The 8 KB body rule** in `infra/modules/platform-runtime/edge.tf`:
   - `SizeRestrictions_BODY` only counts;
   - a new rule, `body-size-limit` (priority 35), blocks bodies over 8 KB as before, except:
     - the model proxy's host (0046);
     - `POST` to a builder session's page or its chat messages: `^(/v1)?/workspaces/ws_…/sessions/ses_…(/messages)?$`.
3. **Tested at deploy** (`scripts/runtime-model-check.sh`):
   - a 20 KB body to a session's messages reaches the API (401 without a session);
   - the same body elsewhere on the main address is still blocked (403).
4. **Pictures** (owner, same day: "drawn placeholders for now"): the sandbox's allow-list does not grow. The agent draws images in the app's style (SVG, CSS) and tells the customer that their own photos can be added later, with the reviewed upload module (hard rule 14).

## Consequences

- A long brief fits in one message. The agent still works in parts: at most 60 steps (0048), and each answer at most 8,192 tokens, so it writes small files.
- Text past the first 8 KB of a chat message is not inspected by the WAF's XSS and SQL rules. The API stores it as text, the web app renders it as text, and the agent treats it as untrusted input (TM-002).
