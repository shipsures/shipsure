// OpenTelemetry traces for the web server (decision 0031). Spans go over
// OTLP/HTTP to the collector sidecar on the task's loopback when
// OTEL_EXPORTER_OTLP_ENDPOINT is set; otherwise tracing stays off.
//
// - Next.js creates its own spans once a tracer provider is registered.
// - Outgoing fetch calls get a span and a `traceparent` header only when
//   they go to the platform API, so the trace continues in the API and no
//   third party (Cognito) receives our trace ids.
// - Before export, query strings are removed from URL attributes: spans name
//   paths, never query values (decision 0031, TM-046).
import { context, propagation, trace } from "@opentelemetry/api";
import { AsyncLocalStorageContextManager } from "@opentelemetry/context-async-hooks";
import { W3CTraceContextPropagator, type ExportResult } from "@opentelemetry/core";
import { OTLPTraceExporter } from "@opentelemetry/exporter-trace-otlp-proto";
import { registerInstrumentations } from "@opentelemetry/instrumentation";
import { UndiciInstrumentation } from "@opentelemetry/instrumentation-undici";
import { resourceFromAttributes } from "@opentelemetry/resources";
import {
  BatchSpanProcessor,
  TracerProvider,
  type ReadableSpan,
  type SpanExporter,
} from "@opentelemetry/sdk-trace";

export const SERVICE_NAME = "shipsure-web";

/** URL-valued attributes whose query string is dropped before export. */
const URL_ATTRIBUTES = ["url.full", "http.url", "http.target", "url.path", "next.route"];

/** Remove the query string and fragment from a URL or path. */
export function withoutQuery(value: string): string {
  const cut = value.search(/[?#]/);
  return cut === -1 ? value : value.slice(0, cut);
}

/** Drop query values from a span's attributes, in place. */
export function scrubSpan(span: ReadableSpan): ReadableSpan {
  const attributes = span.attributes as Record<string, unknown>;
  for (const key of URL_ATTRIBUTES) {
    const value = attributes[key];
    if (typeof value === "string") attributes[key] = withoutQuery(value);
  }
  delete attributes["url.query"];
  return span;
}

/** Wraps an exporter so no span leaves the process with a query value. */
export class ScrubbingExporter implements SpanExporter {
  private readonly inner: SpanExporter;

  constructor(inner: SpanExporter) {
    this.inner = inner;
  }

  export(spans: ReadableSpan[], done: (result: ExportResult) => void): void {
    this.inner.export(spans.map(scrubSpan), done);
  }

  shutdown(): Promise<void> {
    return this.inner.shutdown();
  }

  forceFlush(): Promise<void> {
    return this.inner.forceFlush?.() ?? Promise.resolve();
  }
}

/** Whether an outgoing request goes to the platform API (trace it). */
export function isPlatformApi(origin: string, apiUrl: string | undefined): boolean {
  if (!apiUrl) return false;
  try {
    return new URL(origin).origin === new URL(apiUrl).origin;
  } catch {
    return false;
  }
}

/** Build a provider that exports through `exporter` (scrubbed). */
export function tracerProvider(exporter: SpanExporter): TracerProvider {
  return new TracerProvider({
    resource: resourceFromAttributes({ "service.name": SERVICE_NAME }),
    spanProcessors: [
      new BatchSpanProcessor({
        exporter: new ScrubbingExporter(exporter),
        exportTimeoutMillis: 5000,
      }),
    ],
  });
}

/**
 * Start tracing if OTEL_EXPORTER_OTLP_ENDPOINT is set. Returns the provider,
 * or null when tracing stays off.
 */
export function startTracing(env: NodeJS.ProcessEnv = process.env): TracerProvider | null {
  const endpoint = env.OTEL_EXPORTER_OTLP_ENDPOINT?.trim();
  if (!endpoint) return null;
  const provider = tracerProvider(
    new OTLPTraceExporter({
      url: `${endpoint.replace(/\/+$/, "")}/v1/traces`,
      timeoutMillis: 5000,
    }),
  );
  context.setGlobalContextManager(new AsyncLocalStorageContextManager().enable());
  propagation.setGlobalPropagator(new W3CTraceContextPropagator());
  trace.setGlobalTracerProvider(provider);
  const apiUrl = env.API_INTERNAL_URL;
  registerInstrumentations({
    tracerProvider: provider,
    instrumentations: [
      new UndiciInstrumentation({
        // Untraced requests get no span and no traceparent header.
        ignoreRequestHook: (request) => !isPlatformApi(request.origin, apiUrl),
      }),
    ],
  });
  return provider;
}
