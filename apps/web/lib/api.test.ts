import { describe, expect, it } from "vitest";

import { RubricView, SESSION_COOKIE, Workspace, WorkspacePage, callApi, fetchMe } from "./api";
import { askedAnswers, questionsFor } from "./stack";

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

  it("passes on a named problem type, but not about:blank", async () => {
    const opts = { sessionId: "abc" };
    const limit = {
      type: "urn:shipsure:problem:sandbox-limit",
      title: "Sandbox limit reached",
      status: 409,
    };
    expect(await callApi("http://api", "/x", opts, fakeFetch(409, limit))).toEqual({
      kind: "refused",
      status: 409,
      problem: "urn:shipsure:problem:sandbox-limit",
    });
    const plain = await callApi("http://api", "/x", opts, fakeFetch(409, { type: "about:blank" }));
    expect(plain).toEqual({ kind: "refused", status: 409 });
    expect(plain.kind === "refused" && plain.problem).toBeFalsy();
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

describe("questionsFor", () => {
  const rubric = RubricView.parse({
    version: 1,
    backend: { id: "rust-actix", note: { sv: "s", en: "e" } },
    questions: [
      { id: "public_pages", text: { sv: "1", en: "1" } },
      { id: "findable", ask_if: { public_pages: "yes" }, text: { sv: "2", en: "2" } },
    ],
    options: {
      static: {
        web_kind: "static",
        name: { sv: "a", en: "a" },
        detail: "d",
        extra_monthly_cost_usd: 0,
      },
    },
  });

  it("asks a follow-up only after the answer it depends on", () => {
    expect(questionsFor(rubric, {}).map((q) => q.id)).toEqual(["public_pages"]);
    expect(questionsFor(rubric, { public_pages: "no" }).map((q) => q.id)).toEqual(["public_pages"]);
    expect(questionsFor(rubric, { public_pages: "yes" }).map((q) => q.id)).toEqual([
      "public_pages",
      "findable",
    ]);
  });

  it("drops answers to questions no longer asked", () => {
    expect(askedAnswers(rubric, { public_pages: "no", findable: "yes" })).toEqual({
      public_pages: "no",
    });
    expect(askedAnswers(rubric, { public_pages: "yes", findable: "yes" })).toEqual({
      public_pages: "yes",
      findable: "yes",
    });
  });
});
