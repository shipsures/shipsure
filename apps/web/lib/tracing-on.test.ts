// Tracing switched on registers global state, so it has its own test file
// (vitest isolates files).
import { trace } from "@opentelemetry/api";
import { describe, expect, it } from "vitest";

import { ScrubbingExporter, startTracing } from "./tracing";

describe("web tracing on", () => {
  it("registers a recording tracer when an endpoint is set", async () => {
    const provider = startTracing({
      NODE_ENV: "test",
      OTEL_EXPORTER_OTLP_ENDPOINT: "http://127.0.0.1:9/",
      API_INTERNAL_URL: "http://internal-alb.example",
    });
    expect(provider).not.toBeNull();
    const span = trace.getTracer("t").startSpan("work");
    expect(span.isRecording()).toBe(true);
    span.end();
    // Nothing listens on port 9: the final export fails, which shutdown reports.
    await provider?.shutdown().catch(() => undefined);
  });

  it("flushes an exporter that has no flush of its own", async () => {
    const inner = {
      export: (_spans: unknown, done: (r: { code: number }) => void) => done({ code: 0 }),
      shutdown: () => Promise.resolve(),
    };
    await expect(new ScrubbingExporter(inner).forceFlush()).resolves.toBeUndefined();
  });
});
