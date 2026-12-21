import { describe, expect, it } from "vitest";

import { MAX_BODY_BYTES, forward, targetUrl } from "./backend-proxy";

type Call = { url: string; init: RequestInit | undefined };

function fakeFetch(response: () => Response, calls: Call[] = []): typeof fetch {
  return (async (url: string | URL | Request, init?: RequestInit) => {
    calls.push({ url: String(url), init });
    return response();
  }) as typeof fetch;
}

describe("targetUrl", () => {
  it("stays under the backend's /api", () => {
    expect(targetUrl(["auth", "me"], "?a=1", "http://b")).toBe("http://b/api/auth/me?a=1");
    for (const bad of [[], [".."], ["auth", ".."], ["a/b"], ["a%2fb"], [""], ["a\\b"]]) {
      expect(targetUrl(bad, "", "http://b")).toBeNull();
    }
  });
});

describe("forward", () => {
  it("passes on only the needed headers, and the answer with its cookies", async () => {
    const calls: Call[] = [];
    const answer = () => {
      const h = new Headers({ "content-type": "application/json", "x-internal": "secret" });
      h.append("set-cookie", "__Host-session=abc; Path=/; Secure; HttpOnly; SameSite=Lax");
      return new Response('{"ok":true}', { status: 200, headers: h });
    };
    const request = new Request("http://front/api/auth/sign-in", {
      method: "POST",
      headers: {
        cookie: "c=1",
        origin: "http://front",
        "content-type": "application/json",
        authorization: "x",
        "x-forwarded-for": "1.2.3.4",
      },
      body: "{}",
    });
    const response = await forward(
      request,
      ["auth", "sign-in"],
      fakeFetch(answer, calls),
      "http://b",
    );
    expect(calls[0]?.url).toBe("http://b/api/auth/sign-in");
    expect([...new Headers(calls[0]?.init?.headers).keys()].sort()).toEqual([
      "content-type",
      "cookie",
      "origin",
    ]);
    expect(response.status).toBe(200);
    expect(response.headers.get("x-internal")).toBeNull();
    expect(response.headers.getSetCookie()).toEqual([
      "__Host-session=abc; Path=/; Secure; HttpOnly; SameSite=Lax",
    ]);
    expect(await response.text()).toBe('{"ok":true}');
  });

  it("refuses unsafe paths and large bodies, and reports a missing backend", async () => {
    const calls: Call[] = [];
    const ok = fakeFetch(() => new Response(null, { status: 204 }), calls);
    expect((await forward(new Request("http://front/api/x"), [".."], ok, "http://b")).status).toBe(
      404,
    );
    const big = new Request("http://front/api/x", {
      method: "POST",
      body: "x".repeat(MAX_BODY_BYTES + 1),
    });
    expect((await forward(big, ["x"], ok, "http://b")).status).toBe(413);
    expect(calls).toHaveLength(0);
    expect(
      (
        await forward(
          new Request("http://front/api/x", { method: "DELETE" }),
          ["x"],
          ok,
          "http://b",
        )
      ).status,
    ).toBe(204);
    const failing = (async () => {
      throw new Error("down");
    }) as typeof fetch;
    expect(
      (await forward(new Request("http://front/api/x"), ["x"], failing, "http://b")).status,
    ).toBe(502);
  });
});
