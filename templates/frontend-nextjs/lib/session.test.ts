import { describe, expect, it } from "vitest";

import { SESSION_COOKIE, userForSession } from "./session";

type Call = { url: string; init: RequestInit | undefined };

function fakeFetch(status: number, body: unknown, calls: Call[] = []): typeof fetch {
  return (async (url: string | URL | Request, init?: RequestInit) => {
    calls.push({ url: String(url), init });
    return new Response(JSON.stringify(body), { status });
  }) as typeof fetch;
}

const id = "ab".repeat(32);

describe("userForSession", () => {
  it("makes no call without a well-formed session id", async () => {
    const calls: Call[] = [];
    for (const bad of [undefined, "", "abc", `${id}0`]) {
      expect(await userForSession(bad, fakeFetch(200, {}, calls), "http://b")).toBeNull();
    }
    expect(calls).toHaveLength(0);
  });

  it("passes on only the session cookie and reads the user", async () => {
    const calls: Call[] = [];
    const user = { id: "u1", email: "a", role: "admin" };
    expect(await userForSession(id, fakeFetch(200, user, calls), "http://b")).toEqual(user);
    expect(calls[0]?.url).toBe("http://b/api/auth/me");
    expect(calls[0]?.init?.headers).toEqual({
      cookie: `${SESSION_COOKIE}=${id}`,
      accept: "application/json",
    });
    expect(calls[0]?.init?.redirect).toBe("error");
  });

  it("maps failures", async () => {
    expect(await userForSession(id, fakeFetch(401, {}), "http://b")).toBeNull();
    expect(await userForSession(id, fakeFetch(500, {}), "http://b")).toBe("unavailable");
    expect(
      await userForSession(id, fakeFetch(200, { id: "u", email: "a", role: "x" }), "http://b"),
    ).toBe("unavailable");
    const failing = (async () => {
      throw new Error("down");
    }) as typeof fetch;
    expect(await userForSession(id, failing, "http://b")).toBe("unavailable");
  });
});
