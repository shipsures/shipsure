# 2026-12-23 — fix/builder-preview-entry

## Done

- Staging run 51233271075 (after PR #73) found why the builder test failed:
  - The frame answered 401 every time ("Öppna förhandsvisningen från byggaren igen.").
  - The builder's sandbox reported "preview ready" after 31 seconds, but the preview proxy never logged "preview opened" for its session. So the entry link never reached the proxy.
- **Cause:** a race in the builder. The test pressed "Ladda om förhandsvisningen" before the frame had loaded. The reload replaced the frame's address with `/?v=…`, which cancelled the entry link before it set the preview cookie. Every later load had no cookie. A tester who presses reload early, or whose one-hour cookie runs out, would see the same thing.
- **Fix** (`builder.tsx`):
  - every load of the frame goes through a fresh entry link: the first one, the reload button, and the reloads 8 and 20 seconds after a new checkpoint;
  - the route allows 30 links a minute per person, and the builder needs at most a few;
  - the frame opens once when the app first runs.
- The rest of run 51233271075 passed: GitHub check, sandbox probe, smoke test, sign-in, workspaces, both preview kinds and destroy. The new failure-logs step worked and printed only ids and messages.

## Next

- Merge; the staging run should then pass the builder test (preview, chat, refused key, seeded checkpoint, undo, axe). That is M1.7's acceptance.
- Then: 0043 to Accepted in the index, a `CURRENT_MILESTONE.md` refresh, and M1.8's two decision notes.

## Blocked

- Nothing.
