# M0.9 step 4: traces from the web server (decision 0031)

**Done**
- `apps/web/instrumentation.ts`, Next.js's startup hook: it starts tracing in the Node.js runtime only. The SDK is loaded lazily, so the edge bundle (the proxy) never includes it.
- `apps/web/lib/tracing.ts`:
  - OTLP/HTTP protobuf to the collector sidecar when `OTEL_EXPORTER_OTLP_ENDPOINT` is set, otherwise off;
  - service name `shipsure-web`; W3C trace context; async-hooks context manager. Next.js creates its own spans once a provider is registered;
  - outgoing `fetch` (undici) gets a span and a `traceparent` header **only towards the platform API** (`API_INTERNAL_URL`'s origin), so the trace continues in the API (`tracing-actix-web` accepts `traceparent`) and Cognito never receives our trace ids;
  - a scrubbing exporter removes query strings and fragments from URL attributes before export (TM-046).
- Packages, pinned exactly:
  - `@opentelemetry/api` 1.10.0;
  - `sdk-trace`, `core`, `resources` and `context-async-hooks` 3.2.0;
  - `exporter-trace-otlp-proto` and `instrumentation` 0.303.0;
  - `instrumentation-undici` 0.37.0.

  `@vercel/otel` (2.3.0) was not used: it still requires the older 0.2xx/2.x OpenTelemetry line.

**Verified**
- `lib/tracing.test.ts`:
  - off without an endpoint;
  - query strings removed;
  - an exported span holds the path, never `secret-code` or `url.query`;
  - only the API's origin is traced;
  - nothing is registered when tracing is off.
- `pnpm test` (17 passed), `pnpm lint`, `pnpm typecheck`, Prettier.
- A production build, started with a stand-in collector: a page request produced `POST /v1/traces` (`application/x-protobuf`).

**Not yet**
- The web server's own logs are not JSON yet, so it has no `ERROR`-line alarm (decision 0031 amendment, item 4). Its rate, error and latency come from the load balancer alarms.
- Trace propagation through SQS messages (outbox → worker).
