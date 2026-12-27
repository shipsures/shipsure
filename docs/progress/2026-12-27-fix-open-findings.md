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

## Sandbox build cache (cause found, fixed)

- **The cause:** the evaluation run's printout of a failed case (#87) showed the agent's change *adding* `backend/Cargo.lock`. App repositories were created without the backend's lockfile: the worker skipped it because it names the SDK by path. So every sandbox resolved the versions afresh, and none matched the image's cache: 78 crates and about 115 s per start.
- My earlier local tests copied the template with its lockfile, which is why they matched.
- **Fixed:**
  - **worker** (`apps/worker/src/templates.rs`): the lockfile is copied, and the SDK entry gets the git source pinned to the same commit as `Cargo.toml`, so `cargo build --locked` (the app's Dockerfile) accepts it;
  - **agent runner** (`lockfile.ts`): in the sandbox, Cargo's patch rewrites that entry without a source. Before a change is saved, the entry gets back the source it had in the last commit, and nothing else changes.
- **Local check:** a cache built from the template, then an app-style copy with the pinned lockfile, the patch and `--offline`, compiled only `app` and the SDK, in 1.9 s.
- Projects created before this keep their missing lockfile until the agent's first saved change adds one. New projects start from the cache.
- The extra fields on `backend built` (`compiled`, `cache_hashes`, `online`, `new_hash`) stay, to confirm it on the next deploy.

## Not fixable now

- Payments and new tables need reviewed modules and reviewers (hard rule 14, Phase 3).
- December's usage is over budget; the credits pay. Config recording is narrowed (0049, applied).

## Checked

- agent-runner: 58 tests (3 for the lockfile), tsc, eslint;
- worker: the `templates::` tests (the lockfile is copied and pinned), Clippy;
- API: `chat::` unit tests;
- web: tsc, eslint, 34 tests;
- `tofu validate` on the runtime root;
- `bash -n` on the check script; `check-docs`.
- **Not run:** nothing is deployed (owner, 2026-12-27).
