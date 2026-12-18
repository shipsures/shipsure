import { describe, expect, it } from "vitest";

import { SESSION_COOKIE, fetchMe } from "./api";

type Call = { url: string; init: RequestInit | undefined };

function fakeFetch(status: number, body: unknown, calls: Call[] = []): typeof fetch {
  return (async (url: string | URL | Request, init?: RequestInit) => {
    calls.push({ url: String(url), init });
    return new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    });
  }) as typeof fetch;
}

describe("fetchMe", () => {
  it("is signed out without a session and makes no call", async () => {
    const calls: Call[] = [];
    expect(await fetchMe("http://api", undefined, fakeFetch(200, {}, calls))).toEqual({
      kind: "signed-out",
    });
    expect(calls).toHaveLength(0);
  });

  it("passes on only the session cookie, uncached", async () => {
    const calls: Call[] = [];
    const result = await fetchMe("http://api", "abc", fakeFetch(200, { subject: "user-1" }, calls));
    expect(result).toEqual({ kind: "signed-in", me: { subject: "user-1" } });
    expect(calls[0]?.url).toBe("http://api/v1/me");
    expect(new Headers(calls[0]?.init?.headers).get("cookie")).toBe(`${SESSION_COOKIE}=abc`);
    expect(new Headers(calls[0]?.init?.headers).get("authorization")).toBeNull();
    expect(calls[0]?.init?.cache).toBe("no-store");
  });

  it("maps 401 to signed out and other failures to unavailable", async () => {
    expect(await fetchMe("http://api", "abc", fakeFetch(401, {}))).toEqual({ kind: "signed-out" });
    expect(await fetchMe("http://api", "abc", fakeFetch(503, {}))).toEqual({ kind: "unavailable" });
    expect(await fetchMe("http://api", "abc", fakeFetch(200, { subject: "" }))).toEqual({
      kind: "unavailable",
    });
    const failing = (async () => {
      throw new Error("network");
    }) as unknown as typeof fetch;
    expect(await fetchMe("http://api", "abc", failing)).toEqual({ kind: "unavailable" });
  });
});
