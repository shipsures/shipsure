import { afterEach, describe, expect, it, vi } from "vitest";

import config from "./next.config";

describe("security headers", () => {
  it("keeps the Origin header on same-origin form posts", async () => {
    const rules = (await config.headers?.()) ?? [];
    const policy = rules
      .flatMap((r) => r.headers)
      .find((h) => h.key.toLowerCase() === "referrer-policy")?.value;
    // "no-referrer" makes browsers send `Origin: null` on form POSTs, which
    // the API's CSRF check refuses (staging runs 4 and 5, 2026-12-19).
    expect(policy).toBe("same-origin");
  });
});

describe("local development proxy", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.resetModules();
  });

  it("forwards /v1 to a local API only in development", async () => {
    vi.stubEnv("NODE_ENV", "development");
    vi.stubEnv("API_DEV_PROXY", "http://127.0.0.1:8080");
    vi.resetModules();
    const dev = (await import("./next.config")).default;
    expect(await dev.rewrites?.()).toEqual([
      { source: "/v1/:path*", destination: "http://127.0.0.1:8080/v1/:path*" },
    ]);
  });

  it("forwards nothing in production", async () => {
    vi.stubEnv("NODE_ENV", "production");
    vi.stubEnv("API_DEV_PROXY", "http://127.0.0.1:8080");
    vi.resetModules();
    const prod = (await import("./next.config")).default;
    expect(await prod.rewrites?.()).toEqual([]);
  });
});
