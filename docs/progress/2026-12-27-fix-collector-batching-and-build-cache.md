# 2026-12-27 — fix/collector-batching-and-build-cache

## The second log review (staging run 52107288940, after #88 and #89)

- **#89's fixes work:**
  - warnings fell from about 116 to 37 for a similar run;
  - the request logs now show `request refused: Unauthorized` (26, sandbox apps) and `request refused: NotReady` (18, API) at info;
  - the worker logged one `waiting for the database` per loop, then `database ready`, and no errors;
  - the Next.js `allowedDevOrigins` warning is gone.
- **No agent stopped early:** 4 requests, all `finished`, 51 to 58 s.
- **What is left:**
  - **the OpenTelemetry collector** warns twice at every start that its `batch` processor is deprecated: 28 of the 37 warnings;
  - **the sandbox's backend cache is not used at all:** `backend built` reports `compiled: 78` in every session, starting with `proc_macro2`, `quote` and `syn`. The first build compiles every dependency (111 to 118 s);
  - **expected:**
    - `key-like text removed` (19, in two evaluation sessions, among them the key-request injection case);
    - the deploy's own refusal tests;
    - the webhook secret (`github-app.md`).

## Changed

- **Collector:**
  - batching moved into the two OTLP exporters (`sending_queue.batch`, 5 s flush, as the deprecated processor had);
  - the `batch` processor and its module are removed from the config and the builder manifest;
  - the image build now runs `otelcol validate` on the config, so a bad config fails CI rather than a deploy.
- **Sandbox build cache:**
  - **ruled out locally** (macOS, the same template, toolchain and settings): building an app-style copy against a cache built from the template compiled only `app` and the SDK, even with the SDK rewritten to a commit-pinned git dependency, with the patch, and with the extracted crate sources deleted. So the miss comes from something particular to the image or the sandbox;
  - **why there is no message:** cargo prints a `Dirty` reason only when a cached crate changed. When a crate's hash changes (other settings or versions), it compiles a new copy without saying why;
  - **the first build now runs with `-v`**, and `backend built` gains:
    - `cache_miss`: the first two `Dirty` lines;
    - `cache_hashes`: how many cached `proc_macro2` builds the image holds;
    - `online`: whether the offline build failed and the online retry ran;
    - `new_hash`: the `proc_macro2` build cargo wanted;
  - together these show whether the cache is missing, whether its hash differs, or whether the build went online. The next deploy shows which.

## Checked

`sh -n start.sh`. The collector config is validated by the image build in CI. Local Docker and Go are not available.
