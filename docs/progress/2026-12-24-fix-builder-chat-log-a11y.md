# 2026-12-24 — fix/builder-chat-log-a11y

## Done

- Staging run 51542568040 (after PR #74):
  - **the preview frame now works**: the builder test got the template app ("App") in the frame;
  - it then failed the accessibility check on the builder page with one violation, `listitem: li`;
  - everything else passed: GitHub check, sandbox probe, smoke test, sign-in, workspaces, both preview kinds, destroy (168 resources). Sandbox start times: 96, 54 and 64 seconds.
- **Cause:** the chat was an `<ol role="log">`. The role replaced the list's own role, so its items had no list (WCAG 1.3.1).
- **Fix:** `role="log"` moves to a `div` around a plain `ol` (`builder.tsx`). The test's `getByRole("log")` checks still find it.

## Next

- Merge; the staging run should then pass the rest of the builder test (chat, refused key, seeded checkpoint, undo), which is M1.7's acceptance. Then M1.8.

## Blocked

- Nothing.
