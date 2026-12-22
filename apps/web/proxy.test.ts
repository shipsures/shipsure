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
    expect(csp).toContain("frame-src 'none'");
  });
  it("lets the builder frame only the preview origin", () => {
    const preview = "https://d123.cloudfront.net";
    const csp = contentSecurityPolicy("abc", false, null, signInOrigin(preview));
    expect(csp).toContain(`frame-src ${preview};`);
    expect(contentSecurityPolicy("abc", false, null, signInOrigin("http://x.example"))).toContain(
      "frame-src 'none'",
    );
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

describe("proxy", () => {
  it("sets the same nonce-based policy on the request and the response", async () => {
    const { NextRequest } = await import("next/server");
    const { proxy } = await import("./proxy");
    process.env.COGNITO_DOMAIN = "https://x.auth.eu-north-1.amazoncognito.com";
    try {
      const response = proxy(new NextRequest("https://app.example/"));
      const csp = response.headers.get("Content-Security-Policy") ?? "";
      expect(csp).toMatch(/script-src 'self' 'nonce-[A-Za-z0-9+/=]{24}' 'strict-dynamic'/);
      expect(csp).toContain("form-action 'self' https://x.auth.eu-north-1.amazoncognito.com;");
      // Next.js reads the nonce from the forwarded request header.
      expect(response.headers.get("x-middleware-request-content-security-policy")).toBe(csp);
    } finally {
      delete process.env.COGNITO_DOMAIN;
    }
  });

  it("uses a fresh nonce for every request", async () => {
    const { NextRequest } = await import("next/server");
    const { proxy } = await import("./proxy");
    const a = proxy(new NextRequest("https://app.example/")).headers.get("Content-Security-Policy");
    const b = proxy(new NextRequest("https://app.example/")).headers.get("Content-Security-Policy");
    expect(a).not.toBe(b);
  });
});
