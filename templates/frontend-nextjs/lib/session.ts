// The pre-built session module (protected path when web.kind is server).
// Server components ask the backend who is signed in by passing on the
// browser's session cookie, and nothing else. The cookie is HttpOnly:
// no script in the browser can read it, and this module never exposes it.
import "server-only";

import type { Me } from "@/lib/api";

export const SESSION_COOKIE = "__Host-session";
const TIMEOUT_MS = 3000;

/** The backend's address as seen from this server. */
export function backendUrl(): string {
  return (process.env.BACKEND_URL ?? "http://127.0.0.1:8080").replace(/\/$/, "");
}

/**
 * The signed-in user for a session id, `null` without a live session, or
 * "unavailable" when the backend does not answer properly.
 */
export async function userForSession(
  sessionId: string | undefined,
  fetchImpl: typeof fetch = fetch,
  base: string = backendUrl(),
): Promise<Me | null | "unavailable"> {
  if (!sessionId || !/^[0-9a-f]{64}$/.test(sessionId)) return null;
  try {
    const response = await fetchImpl(`${base}/api/auth/me`, {
      headers: { cookie: `${SESSION_COOKIE}=${sessionId}`, accept: "application/json" },
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    if (response.status === 401) return null;
    if (!response.ok) return "unavailable";
    const body = (await response.json()) as Partial<Me>;
    return typeof body.id === "string" &&
      typeof body.email === "string" &&
      (body.role === "member" || body.role === "admin")
      ? { id: body.id, email: body.email, role: body.role }
      : "unavailable";
  } catch {
    return "unavailable";
  }
}
