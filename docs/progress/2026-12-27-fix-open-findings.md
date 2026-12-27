# 2026-12-27 — open findings (on fix/collector-batching-and-build-cache)

The owner asked to fix the open items without deploying, and reported two new ones from the builder.

## "Något gick fel" on a long request (fixed)

- **What happened:** the owner asked for a whole webshop (session `…nhjz5q`, 34 model calls). Twice the model's answer stopped at the proxy's output limit of 8,192 tokens while it wrote one large file. The SDK then failed on the half-written tool call (`agent failed`, `TypeError`), and the customer got the failure message.
- **Fixed in the agent runner:**
  - the instructions ask for small files: at most about 300 lines, one component or data file per `write_file`;
  - when an answer stops at the limit (`finishReason: length`), or the request fails after one did, the runner keeps the turn's finished work, drops the tool calls that never ran, and sends the model a note to write smaller files and go on (`agent cut off`, at most twice);
  - two tests: cut-off text, and a failure after a cut-off tool call. They found that passing an unanswered tool call back makes the next call fail (`MissingToolResultsError`), hence `withoutUnansweredCalls`.
- The 8,192-token cap stays: it bounds the cost of each call (0045).

## Long prompts (fixed, decision 0050)

- The STYLIEN brief was about 9,000 characters; the box took 4,000.
- The limit is now 16,000 characters: API, text box, messages.
- **WAF:** the 8 KB body rule now only counts. A new rule, `body-size-limit`, blocks the same bodies except the model host (0046) and `POST` to a builder session's page or messages.
- **Deploy check:** a 20 KB chat message reaches the API (401), and the same body elsewhere is still blocked (403).

## Pictures (decided, 0050)

The allow-list does not grow. The agent draws images in the app's style (SVG, CSS) and says that the customer's own photos can come later (upload module).

## Sandbox build cache (diagnosis ready)

- Locally, the cache matched in every case tried: the app-style rewrite, the SDK pinned to a commit, the extracted crate sources deleted. So the miss is particular to the image.
- `backend built` now reports `cache_hashes`, `online` and `new_hash` (see the branch's other note). The first deploy shows the cause.

## Not fixable now

- Payments and new tables need reviewed modules and reviewers (hard rule 14, Phase 3).
- December's usage is over budget; the credits pay. Config recording is narrowed (0049, applied).

## Checked

- agent-runner: 55 tests, tsc, eslint;
- API: `chat::` unit tests;
- web: tsc, eslint, 34 tests;
- `tofu validate` on the runtime root;
- `bash -n` on the check script; `check-docs`.
- **Not run:** nothing is deployed (owner, 2026-12-27).
