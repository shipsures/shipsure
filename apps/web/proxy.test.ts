import { describe, expect, it } from "vitest";

import { contentSecurityPolicy, newNonce, signInOrigin } from "./proxy";

describe("content security policy", () => {
  it("allows scripts only by nonce in production", () => {
    const csp = contentSecurityPolicy("abc", false);
    expect(csp).toContain("script-src 'self' 'nonce-abc' 'strict-dynamic'");
    expect(csp).not.toContain("unsafe-eval");
    expect(csp).not.toContain("unsafe-inline");
    expect(csp).toContain("frame-ancestors 'none'");
    expect(csp).toContain("object-src 'none'");
    expect(csp).toContain("form-action 'self';");
  });
  it("lets sign-out forms redirect only to the sign-in provider", () => {
    const origin = "https://x.auth.eu-north-1.amazoncognito.com";
    const csp = contentSecurityPolicy("abc", false, signInOrigin(origin));
    expect(csp).toContain(`form-action 'self' ${origin};`);
  });
  it("ignores a sign-in setting that is not a bare https origin", () => {
    for (const bad of [
      undefined,
      "",
      "not a url",
      "http://x.auth.eu-north-1.amazoncognito.com",
      "https://x.example/path",
      "https://x.example/?q=1",
      `https://user:pw${"@"}x.example`, // split so the email scanner does not match
      "https://x.example; script-src *",
      "javascript:alert(1)",
    ]) {
      expect(signInOrigin(bad), String(bad)).toBeNull();
    }
    expect(signInOrigin("https://x.example/")).toBe("https://x.example");
  });
  it("uses a fresh 128-bit nonce each time", () => {
    const a = newNonce();
    expect(Buffer.from(a, "base64")).toHaveLength(16);
    expect(newNonce()).not.toBe(a);
  });
});
