// Forward /api requests to the app's own backend (protected path). The
// browser sees one origin; the backend checks the session cookie and the
// Origin header itself. Only the headers the backend needs pass through,
// bodies are size-limited, and the target is always under BACKEND_URL/api/.
import "server-only";

import { backendUrl } from "@/lib/session";

export const MAX_BODY_BYTES = 64 * 1024;
const TIMEOUT_MS = 10_000;
const REQUEST_HEADERS = ["cookie", "origin", "content-type", "accept", "idempotency-key"];
const RESPONSE_HEADERS = ["content-type", "set-cookie", "cache-control"];

/** The backend URL for path segments, or null if any segment is unsafe. */
export function targetUrl(
  segments: readonly string[],
  search: string,
  base: string = backendUrl(),
): string | null {
  const safe = segments.every(
    (s) => s.length > 0 && s !== "." && s !== ".." && !/[/\\?#%]/.test(s),
  );
  if (!safe || segments.length === 0) return null;
  return `${base}/api/${segments.map(encodeURIComponent).join("/")}${search}`;
}

export async function forward(
  request: Request,
  segments: readonly string[],
  fetchImpl: typeof fetch = fetch,
  base: string = backendUrl(),
): Promise<Response> {
  const url = targetUrl(segments, new URL(request.url).search, base);
  if (!url)
    return Response.json({ status: 404, title: "Not Found", type: "about:blank" }, { status: 404 });
  const headers = new Headers();
  for (const name of REQUEST_HEADERS) {
    const value = request.headers.get(name);
    if (value !== null) headers.set(name, value);
  }
  let body: ArrayBuffer | null = null;
  if (request.method !== "GET" && request.method !== "HEAD") {
    body = await request.arrayBuffer();
    if (body.byteLength > MAX_BODY_BYTES) {
      return Response.json(
        { status: 413, title: "Content Too Large", type: "about:blank" },
        { status: 413 },
      );
    }
  }
  try {
    const upstream = await fetchImpl(url, {
      method: request.method,
      headers,
      body,
      redirect: "manual",
      cache: "no-store",
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    const out = new Headers();
    for (const name of RESPONSE_HEADERS) {
      if (name === "set-cookie") {
        for (const cookie of upstream.headers.getSetCookie()) out.append("set-cookie", cookie);
      } else {
        const value = upstream.headers.get(name);
        if (value !== null) out.set(name, value);
      }
    }
    const noBody = upstream.status === 204 || upstream.status === 304;
    return new Response(noBody ? null : await upstream.arrayBuffer(), {
      status: upstream.status,
      headers: out,
    });
  } catch {
    return Response.json(
      { status: 502, title: "Bad Gateway", type: "about:blank" },
      { status: 502 },
    );
  }
}
