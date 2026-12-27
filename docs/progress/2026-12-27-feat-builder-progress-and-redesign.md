# Progress: the builder shows the agent's progress, and a redesign of the web app (feat/builder-progress-and-redesign)

The owner asked (2026-12-27) for the app to "give some feedback and actually show that it's working", and for a full redesign that looks more professional. This branch also carries `fix/agent-long-tool-calls` (decision 0051), at the owner's request to ship both in one deploy.

## Done

- **Agent activity end to end (decision 0052):**
  - the runner reports one of five fixed kinds (`thinking`, `reading`, `changing`, `checking`, `saving`) as it works (`ActivityReporter`, `TOOL_ACTIVITY`). Updates are ordered, and a lost one never fails the agent;
  - the model proxy has `POST /v1/session/activity`, which takes only those kinds and needs the session's credential;
  - migration `0011` adds `builder_sessions.activity` and `activity_at` (nullable, with a check constraint). The agent's reply clears them;
  - the builder's event stream sends `activity` events;
  - the builder shows a progress panel while a message waits for its reply: the current step in plain words, a five-step trail, and the time since the message was sent. After 3 minutes without a sign from the agent, it says "still working".
- **Redesign of every page:**
  - tokens in `app/globals.css`: fjord ground, ink, harbour teal for actions, signal amber only for "the assistant is working";
  - one typeface, Schibsted Grotesk (OFL, `@fontsource-variable/schibsted-grotesk` 5.3.1, pinned exactly, three weeks old, so no exception to the release-age rule);
  - shared classes in `app/ui.ts`;
  - a header with the mark, breadcrumbs, administration and sign-out (`app/shell.tsx`);
  - the home page has a welcome for visitors who are not signed in, and a workspace list;
  - the workspace page has two columns (projects and the new-project form; members and invitations), and the answers are chips;
  - the builder fills the screen: chat bubbles, Enter to send, the chat kept at its newest message, the preview with a status bar, the changes with undo below it, and a starting state with elapsed time;
  - the admin and invitation pages share the same look.
  - Every visible text is in `messages/sv.json` and `en.json`.
- **Kept for the staging tests:** every accessible name and text the browser tests use: one status region on the builder, "Du:" and "Assistenten:" in the log, the list "Ändringar", and the button names, including "Ladda om förhandsvisningen" and "Stoppa förhandsvisningen" (visible text "Ladda om" and "Stoppa", label in name).

## Checked locally

- agent-runner: vitest (63), tsc, eslint.
- web: vitest (38), tsc, eslint, `next build`.
- Clippy on db, api and model-proxy with warnings denied; the API's `chat::` unit tests.
- The SQLx query cache was regenerated against a throwaway PostgreSQL 14 with all migrations. Only the three changed queries differ.
- **A production build in a headless browser,** using a temporary page with sample data that was not committed:
  - screenshots at 1440 and 390 pixels;
  - the chat stays at its newest message;
  - no CSP errors;
  - axe (WCAG 2.2 AA tags) has no violations on the home page and the builder, after the trail's contrast was fixed.

## Not run locally

- **The database tests** (`crates/db/tests/model.rs` activity test, `apps/model-proxy/tests/proxy.rs` activity checks): Docker cannot start containers on this machine. CI runs them.
- **The workspace page in a browser:** it needs the API. The staging browser tests cover it.

## Next

- Deploy, then watch the progress panel on staging during a real request.
