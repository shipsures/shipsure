import { describe, expect, it } from "vitest";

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
