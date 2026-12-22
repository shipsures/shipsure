// Content Security Policy with a fresh nonce on every page request. Next.js
// reads the nonce from the request's CSP header and adds it to its own
// inline scripts. This file is a protected path (always reviewed).
import { NextResponse, type NextRequest } from "next/server";

// The sign-in provider's origin (COGNITO_DOMAIN, for example
// https://x.auth.eu-north-1.amazoncognito.com). Sign-out is a form POST to the
// API, which answers 303 to the provider's /logout; browsers apply form-action
// to every redirect after a form, so the provider must be listed. Anything
// that is not a bare https origin is ignored: the policy stays 'self' only.
export function signInOrigin(value: string | undefined): string | null {
  if (!value) return null;
  try {
    const url = new URL(value);
    if (url.protocol !== "https:" || url.username || url.password) return null;
    if (url.pathname !== "/" || url.search || url.hash) return null;
    return url.origin;
  } catch {
    return null;
  }
}

export function contentSecurityPolicy(
  nonce: string,
  dev: boolean,
  signIn: string | null = null,
  preview: string | null = null,
): string {
  return [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${dev ? " 'unsafe-eval'" : ""}`,
    `style-src 'self' 'nonce-${nonce}'`,
    "img-src 'self' data:",
    "font-src 'self'",
    "connect-src 'self'",
    // The builder shows the preview in a frame from its own origin only
    // (PREVIEW_ORIGIN; decision 0043).
    `frame-src ${preview ?? "'none'"}`,
    "object-src 'none'",
    "base-uri 'self'",
    `form-action 'self'${signIn ? ` ${signIn}` : ""}`,
    "frame-ancestors 'none'",
    "upgrade-insecure-requests",
  ].join("; ");
}

export function newNonce(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Buffer.from(bytes).toString("base64");
}

export function proxy(request: NextRequest) {
  const csp = contentSecurityPolicy(
    newNonce(),
    process.env.NODE_ENV === "development",
    signInOrigin(process.env.COGNITO_DOMAIN),
    signInOrigin(process.env.PREVIEW_ORIGIN),
  );
  const requestHeaders = new Headers(request.headers);
  requestHeaders.set("Content-Security-Policy", csp);
  const response = NextResponse.next({ request: { headers: requestHeaders } });
  response.headers.set("Content-Security-Policy", csp);
  return response;
}

export const config = {
  matcher: [
    {
      source: "/((?!_next/static|_next/image|favicon.ico|healthz).*)",
      missing: [
        { type: "header", key: "next-router-prefetch" },
        { type: "header", key: "purpose", value: "prefetch" },
      ],
    },
  ],
};
