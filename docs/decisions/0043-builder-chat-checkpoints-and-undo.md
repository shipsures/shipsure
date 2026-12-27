# 0043. The builder: chat, checkpoints, undo and the preview frame (M1.7)

- Status: Accepted (PR #72, merged by the owner 2026-12-22; staging acceptance 2026-12-24, run 51591586765)
- Date: 2026-12-22
- Deciders: owner
- Builds on: 0035 (ids and tables), 0040 (app repositories), 0041 (sandboxes and previews)
- Amends:
  - `AGENTS.md` §11: the id prefix `chk_` (checkpoint);
  - `docs/plan/16-platform-data-model-and-api.md`: `checkpoints` is a core table; `messages` records its author and an idempotency key;
  - decision 0041 §4: the preview cookie is partitioned, and the builder origin may frame the preview.

## Context

M1.7 gives testers the builder:
- a chat panel and a preview panel;
- a status strip;
- live updates per session;
- a history of changes in plain language, with undo.

Plan section 8 makes checkpoints commits on the session's working branch. TM-051 requires that undo never rewrites history.

The agent arrives in M1.8. Until then the chat stores what the customer writes, and the history shows checkpoints that something else recorded. In the deploy, that is a seeded one.

## Decision

### 1. Data

- **`checkpoints`** (migration 0009, id `chk_`):
  - one row per commit on the working branch: session, commit id, kind (`change` or `undo`), a plain-language summary, and for an undo, the checkpoint it undid;
  - row-level security on the workspace, like every other table;
  - the application role may only insert and select (append-only).
- **`messages`** gains two nullable columns:
  - `author_id`, the user who wrote it;
  - `client_key`, unique per session, so a retried send stores the message once.

Both changes only expand the schema: the previous release keeps working.

### 2. API

All routes are under the workspace gate, editors and owners only.

| Route | Purpose | Limit per person |
| --- | --- | --- |
| `POST …/sessions/{id}/messages` | Send a message | 20 a minute |
| `GET …/sessions/{id}/messages` | Messages, oldest first, paged with `after` | 120 a minute |
| `GET …/sessions/{id}/checkpoints` | Checkpoints, oldest first | 120 a minute |
| `POST …/sessions/{id}/checkpoints/{chk}/undo` | Queue an undo (202) | 20 a minute |
| `GET …/sessions/{id}/events` | Server-sent events: `session`, `message`, `checkpoint` *(Amended by [0052](0052-builder-shows-agent-activity.md): and `activity`)* | 30 connections a minute |

Rules for messages:
- A message is 1 to 4,000 characters. A longer one is refused with `urn:shipsure:problem:message-too-long`. *(Amended by [0050](0050-long-chat-messages.md): 16,000 characters.)*
- **Key-like text is refused before it is stored or logged.** The answer is 422 with `urn:shipsure:problem:secret-in-message`, and only the kind of key is logged (TM-006). The customer is told to replace the key and that keys will go into a secure field (Phase 2).
- The detector is `shipsure_domain::secrets`. It covers:
  - known formats: AWS, GitHub, Stripe, Slack, Google, `sk-…` keys, private key blocks and JSON Web Tokens;
  - any token of 32 or more key characters that mixes letters and digits and has more than 4.2 bits of entropy per character. Commit ids and UUIDs stay below that.

  Property tests check both directions.

Rules for the event stream:
- It polls the database every 2 seconds and sends only what is new.
- It sends a keep-alive comment every 15 seconds, so CloudFront and the load balancer keep it open.
- It ends after 30 minutes; the browser reconnects by itself.
- An open stream counts as activity every 30 seconds, so an open builder keeps its sandbox from the idle stop.
- Each person may hold three streams per API task (TM-052). The count is per task, like the rate limits (0036).

### 3. Undo

1. The API audits the request and queues `checkpoint.undo` through the outbox.
2. The worker reads the checkpoint's commit and its first parent, and adds **one new commit** on top of the branch, whose tree is that parent's tree.
3. It moves the branch with `force: false`. The organisation's ruleset refuses anything but a fast-forward on `work/**` anyway (0040).
4. It records the new commit as a checkpoint of kind `undo`.

Undo means "back to how it was before this change". If the branch already has that tree, nothing is committed, so a repeated undo is harmless. Every earlier checkpoint stays on the branch.

**The sandbox follows the branch.** Every 5 seconds `start.sh` fetches the branch and merges it fast-forward only, so local work is never overwritten. The development servers pick up the changed files.

The sandbox's token lasts under an hour. After that, fetching fails and is logged once, and later undos reach the sandbox only after a new session. M1.8 gives the agent a fresh per-session credential through the model proxy (TM-015), which can also refresh this.

### 4. The preview in a frame

The builder shows the preview in an `iframe` from the preview's own origin, so the preview and the builder still share no cookies (TM-011).

To make the frame work:
- **The preview cookie is `SameSite=None; Partitioned`** (CHIPS). A partitioned cookie exists only under the top-level site that set it:
  - the preview itself, when opened in its own tab;
  - the builder, inside its frame.

  Another site that embeds or calls the preview sends no cookie, which keeps the old Lax protection.
- **Every response of the preview proxy allows framing by the builder's origin only** (`BUILDER_ORIGIN`). The proxy's own pages say `frame-ancestors <builder>`. For proxied responses, the proxy:
  - drops the app's `X-Frame-Options`;
  - removes `frame-ancestors` from the app's policy and keeps the rest;
  - adds its own `frame-ancestors <builder>`.

  This applies to previews only. A published app keeps its own policy.
- The builder's policy allows `frame-src` for the preview origin only (`PREVIEW_ORIGIN`). Everything else stays `'self'`.
- The frame is sandboxed with `allow-scripts allow-same-origin allow-forms`: no pop-ups and no top-level navigation.

After a new checkpoint, the builder reloads the frame at 8 and 20 seconds, once the sandbox has fetched the commit. Live reload over WebSockets stays for M1.8; the preview proxy answers 501 to upgrades until then.

### 5. The deploy's seeded checkpoint

The browser test needs a checkpoint before the agent exists.
- A one-off worker task, `shipsure-worker checkpoint-seed <workspace> <session>`, run by `scripts/e2e-checkpoint-seed.sh`, changes the page title of the test project on the session's branch and records the checkpoint.
- The worker refuses any repository whose name does not start with `e2e-`. Those are the browser tests' own repositories, which the deploy deletes afterwards (0041 §6).

### 6. The interface

- The builder page is `/workspaces/{id}/sessions/{session}`, in Swedish first and English second.
- It shows the notice from 0040 that the app's code is public during testing.
- It says plainly that changes through the chat arrive in the next step.
- The browser test runs axe against WCAG 2.2 AA on the workspace and builder pages. The previewed app is excluded.

## Consequences

- A tester can open the builder, see the app in the preview, chat, and undo a change; the preview shows the earlier state.
- A key pasted in chat is never stored or logged.
- Undo cannot lose history.
- Previews can be framed only by the builder. The cookie change is covered by the proxy tests and the browser test's cookie checks.
- Message and stream limits are per API task, as the other rate limits are, until a shared store exists.

## Alternatives considered

- **Opening the preview only in a new tab.** That is simpler, but it does not meet "a preview panel that shows the running app" (plan section 8).
- **Undo with `git revert` of one commit.** The plan asks for a restore of an earlier state. Restoring a tree also covers several later changes.
- **WebSockets for live updates.** Server-sent events need no new infrastructure and pass CloudFront as they are.
- **A test-only API route to seed checkpoints.** That would be a production endpoint that exists only for tests. A one-off task with the worker's role, limited to test repositories, keeps the public API clean.
