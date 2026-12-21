// Calls to the app's own backend under /api on the same origin. The
// browser sends the session cookie (HttpOnly; scripts never see it) and
// its Origin header, which the backend checks on every change.

export type Me = { id: string; email: string; role: "member" | "admin" };

export type Outcome =
  "ok" | "invalid" | "unauthorized" | "forbidden" | "not-found" | "too-many" | "unavailable";

/** What a status code means for the page. */
export function outcome(status: number): Outcome {
  if (status >= 200 && status < 300) return "ok";
  if (status === 400) return "invalid";
  if (status === 401) return "unauthorized";
  if (status === 403) return "forbidden";
  if (status === 404) return "not-found";
  if (status === 429) return "too-many";
  return "unavailable";
}

/** POST a JSON body to `path`. */
export async function post(
  path: string,
  body: unknown,
  fetchImpl: typeof fetch = fetch,
): Promise<Outcome> {
  try {
    const response = await fetchImpl(path, {
      method: "POST",
      headers: { "content-type": "application/json", accept: "application/json" },
      body: JSON.stringify(body),
      credentials: "same-origin",
    });
    return outcome(response.status);
  } catch {
    return "unavailable";
  }
}

/** The signed-in user, `null` when signed out, or "unavailable". */
export async function me(fetchImpl: typeof fetch = fetch): Promise<Me | null | "unavailable"> {
  try {
    const response = await fetchImpl("/api/auth/me", {
      headers: { accept: "application/json" },
      credentials: "same-origin",
    });
    if (response.status === 401) return null;
    if (!response.ok) return "unavailable";
    const body = (await response.json()) as Partial<Me>;
    return typeof body.email === "string" &&
      typeof body.id === "string" &&
      (body.role === "member" || body.role === "admin")
      ? { id: body.id, email: body.email, role: body.role }
      : "unavailable";
  } catch {
    return "unavailable";
  }
}

/**
 * The token from an email link's fragment (`/verify-email#<token>`), which
 * browsers never send to a server. The caller removes it from the address
 * bar afterwards.
 */
export function tokenFromHash(hash: string): string | null {
  const token = hash.startsWith("#") ? hash.slice(1) : hash;
  return /^[0-9a-f]{64}$/.test(token) ? token : null;
}
