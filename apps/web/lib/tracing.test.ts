import { trace } from "@opentelemetry/api";
import { InMemorySpanExporter } from "@opentelemetry/sdk-trace";
import { describe, expect, it } from "vitest";

import { isPlatformApi, startTracing, tracerProvider, withoutQuery } from "./tracing";

describe("web tracing", () => {
  it("stays off without an OTLP endpoint", () => {
    expect(startTracing({ NODE_ENV: "test" })).toBeNull();
    expect(startTracing({ NODE_ENV: "test", OTEL_EXPORTER_OTLP_ENDPOINT: "  " })).toBeNull();
  });

  it("drops query strings and fragments", () => {
    expect(withoutQuery("/v1/me?code=abc&state=xyz")).toBe("/v1/me");
    expect(withoutQuery("http://alb.internal/v1/me#frag")).toBe("http://alb.internal/v1/me");
    expect(withoutQuery("/healthz")).toBe("/healthz");
  });

  it("exports spans without query values", async () => {
    const memory = new InMemorySpanExporter();
    const provider = tracerProvider(memory);
    const span = provider.getTracer("test").startSpan("GET /v1/auth/callback", {
      attributes: {
        "url.full": "http://alb.internal/v1/auth/callback?code=secret-code&state=s",
        "http.target": "/v1/auth/callback?code=secret-code",
        "url.query": "code=secret-code",
      },
    });
    span.end();
    await provider.forceFlush();

    const exported = JSON.stringify(memory.getFinishedSpans().map((s) => s.attributes));
    expect(exported).toContain("/v1/auth/callback");
    expect(exported).not.toContain("secret-code");
    expect(exported).not.toContain("url.query");
    await provider.shutdown();
  });

  it("traces only calls to the platform API", () => {
    const api = "http://internal-alb.eu-north-1.elb.amazonaws.com";
    expect(isPlatformApi("http://internal-alb.eu-north-1.elb.amazonaws.com", api)).toBe(true);
    expect(isPlatformApi("https://shipsure-dev.auth.eu-north-1.amazoncognito.com", api)).toBe(
      false,
    );
    expect(isPlatformApi("http://internal-alb.eu-north-1.elb.amazonaws.com", undefined)).toBe(
      false,
    );
    expect(isPlatformApi("not a url", api)).toBe(false);
  });

  it("does not register anything globally when off", () => {
    startTracing({ NODE_ENV: "test" });
    expect(trace.getTracer("x").startSpan("y").isRecording()).toBe(false);
  });
});
