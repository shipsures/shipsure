import { afterEach, describe, expect, it, vi } from "vitest";

import { register } from "./instrumentation";

describe("instrumentation", () => {
  afterEach(() => vi.unstubAllEnvs());

  it("does nothing outside the Node.js runtime", async () => {
    vi.stubEnv("NEXT_RUNTIME", "edge");
    await expect(register()).resolves.toBeUndefined();
  });

  it("starts tracing in the Node.js runtime (off without an endpoint)", async () => {
    vi.stubEnv("NEXT_RUNTIME", "nodejs");
    vi.stubEnv("OTEL_EXPORTER_OTLP_ENDPOINT", "");
    await expect(register()).resolves.toBeUndefined();
  });
});
