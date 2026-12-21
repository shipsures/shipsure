import { describe, expect, it } from "vitest";

import { SESSION_COOKIE, Workspace, WorkspacePage, callApi, fetchMe } from "./api";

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

describe("callApi", () => {
  it("makes no call without a session", async () => {
    const calls: Call[] = [];
    expect(
      await callApi(
        "http://api",
        "/v1/workspaces",
        { sessionId: undefined },
        fakeFetch(200, {}, calls),
      ),
    ).toEqual({
      kind: "signed-out",
    });
    expect(calls).toHaveLength(0);
  });

  it("passes on the cookie, the browser's origin and the key, and parses the answer", async () => {
    const calls: Call[] = [];
    const ws = { id: "ws_01", name: "A", role: "owner" };
    const result = await callApi(
      "http://api",
      "/v1/workspaces",
      {
        sessionId: "abc",
        method: "POST",
        body: { name: "A" },
        origin: "https://platform.test",
        idempotencyKey: "k-1",
        schema: Workspace,
      },
      fakeFetch(201, ws, calls),
    );
    expect(result).toEqual({ kind: "ok", status: 201, data: ws });
    const init = calls[0]?.init;
    expect(init?.method).toBe("POST");
    expect(init?.body).toBe(JSON.stringify({ name: "A" }));
    expect(init?.headers).toEqual({
      cookie: `${SESSION_COOKIE}=abc`,
      accept: "application/json",
      "content-type": "application/json",
      origin: "https://platform.test",
      "idempotency-key": "k-1",
    });
    expect(init?.redirect).toBe("error");
  });

  it("sends no body, origin or key when there are none", async () => {
    const calls: Call[] = [];
    expect(
      await callApi(
        "http://api",
        "/v1/x",
        { sessionId: "abc", method: "DELETE" },
        fakeFetch(200, null, calls),
      ),
    ).toEqual({
      kind: "ok",
      status: 200,
      data: null,
    });
    expect(calls[0]?.init?.body).toBeNull();
    expect(calls[0]?.init?.headers).toEqual({
      cookie: `${SESSION_COOKIE}=abc`,
      accept: "application/json",
    });
  });

  it("maps statuses to what the page can say", async () => {
    const opts = { sessionId: "abc" };
    expect(await callApi("http://api", "/x", opts, fakeFetch(401, {}))).toEqual({
      kind: "signed-out",
    });
    for (const status of [400, 403, 404, 409, 429]) {
      expect(await callApi("http://api", "/x", opts, fakeFetch(status, {}))).toEqual({
        kind: "refused",
        status,
      });
    }
    expect(await callApi("http://api", "/x", opts, fakeFetch(503, {}))).toEqual({
      kind: "unavailable",
    });
  });

  it("treats a malformed answer or a network failure as unavailable", async () => {
    const opts = { sessionId: "abc", schema: WorkspacePage };
    expect(await callApi("http://api", "/x", opts, fakeFetch(200, { items: "nope" }))).toEqual({
      kind: "unavailable",
    });
    const failing = (async () => {
      throw new Error("down");
    }) as typeof fetch;
    expect(await callApi("http://api", "/x", opts, failing)).toEqual({ kind: "unavailable" });
  });
});
