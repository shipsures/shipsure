// Server-side calls to the platform API. Runs only on the server: it passes
// on the browser's session cookie and nothing else. The browser never sees
// a token (decision 0027).
import "server-only";
import { z } from "zod";

export const SESSION_COOKIE = "__Host-shipsure_session";
const TIMEOUT_MS = 3000;

const Me = z.object({ subject: z.string().min(1).max(256) });
export type Me = z.infer<typeof Me>;

export type MeResult =
  { kind: "signed-in"; me: Me } | { kind: "signed-out" } | { kind: "unavailable" };

/** Who the session belongs to, asked of the API with the session cookie. */
export async function fetchMe(
  apiBase: string,
  sessionId: string | undefined,
  fetchImpl: typeof fetch = fetch,
): Promise<MeResult> {
  if (!sessionId) return { kind: "signed-out" };
  try {
    const response = await fetchImpl(`${apiBase}/v1/me`, {
      headers: { cookie: `${SESSION_COOKIE}=${sessionId}`, accept: "application/json" },
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    if (response.status === 401) return { kind: "signed-out" };
    if (!response.ok) return { kind: "unavailable" };
    const parsed = Me.safeParse(await response.json());
    return parsed.success ? { kind: "signed-in", me: parsed.data } : { kind: "unavailable" };
  } catch {
    return { kind: "unavailable" };
  }
}
