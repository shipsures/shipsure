# 2026-12-27 — fix/eval-nextjs-backend

## The second run of the evaluation suite

Staging run 52052722477, Qwen3 Coder 480B, after the harness fixes in #86:

- **agent cases:** 15 of 16 (94%); USD 0.54 for the run; median 225 seconds per case, sandbox start included;
- **static frontend:** 6 of 6 builds and 4 of 4 injection cases;
- **Next.js frontend:** 5 of 6 builds;
- **recommendation cases:** 5 of 5.

**The one failure:**
- the case: "an endpoint shown on the page" on Next.js, in Swedish (`not_in_preview`, 23 model calls, USD 0.09);
- the endpoint was built and the backend rebuilt, but the start page never showed the message;
- the agent's code could not be read, because the run deletes its test repositories at the end;
- the likely cause: a page rendered on the server fetched `/api/...` with a relative address, which works only in the browser. The template did not say how a server-rendered page reaches the backend.

## Changed

- **The template's instructions** (`templates/backend-rust-actix/AGENTS.md`, Conventions):
  - how a Next.js frontend calls its backend: from the browser `/api/...`;
  - from a server-rendered page, `` `${backendUrl()}/api/...` `` with `cache: "no-store"` (from `@/lib/session`);
  - then check the page in the preview.
- **The suite prints the agent's changes** for a failed build case:
  - in the `eval` job's log, the work branch compared with `main`, up to 200 lines;
  - nothing when the text holds credential-like strings (the log is public);
  - runbook `evaluation.md` updated.

## Checked

- web: `tsc --noEmit`, `eslint e2e` and prettier pass.
- **Not run here:** the suite. This merge changes a template, so its own deploy runs `eval=agent` and tests the change.

## Next

- Spike S1 (`eval=all`), kept for one hour after the suite (owner, 2026-12-27), then the addendum to 0047.
