import { describe, expect, it } from "vitest";

import {
  ACTIVITY_REPEAT_MS,
  ActivityReporter,
  type ActivityKind,
  ProxyUnavailable,
  SessionClient,
  SessionEnded,
  budgetLimit,
} from "./proxy.js";
import { fakeProxy } from "./test/fixtures.js";

describe("git tokens", () => {
  it("are reused until shortly before they run out", async () => {
    let now = 0;
    const p = fakeProxy();
    const client = new SessionClient("https://x.test", "c", p.fetchFn, () => now);
    await client.gitToken();
    now = 2_000_000;
    await client.gitToken();
    expect(p.calls).toHaveLength(1);
    now = 2_950_000;
    await client.gitToken();
    expect(p.calls).toHaveLength(2);
  });
});

describe("the session routes", () => {
  it("send the credential on every call and the reply with its key", async () => {
    const p = fakeProxy();
    await p.client.messages("msg_1");
    await p.client.reply("Klart", "msg_1-reply");
    await p.client.checkpoint("a".repeat(40), "Ny knapp", "Added a button");
    expect(await p.client.gitToken()).toEqual({ token: "ghs_fake", use_for_seconds: 3000 });
    expect(p.calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /v1/session/messages?after=msg_1",
      "POST /v1/session/messages",
      "POST /v1/session/checkpoints",
      "POST /v1/session/git-token",
    ]);
    expect(p.calls.every((c) => c.auth === "Bearer v1.model.cred")).toBe(true);
    expect(p.calls[1]?.body).toEqual({ content: "Klart", client_key: "msg_1-reply" });
    expect(p.calls[2]?.body).toEqual({
      commit: "a".repeat(40),
      summary: "Ny knapp",
      technical_summary: "Added a button",
    });
  });

  it("report an ended session and an unavailable proxy", async () => {
    const ended = fakeProxy({
      "GET /v1/session/messages": () => new Response(null, { status: 401 }),
    });
    await expect(ended.client.messages()).rejects.toBeInstanceOf(SessionEnded);
    const down = fakeProxy({
      "POST /v1/session/git-token": () => new Response(null, { status: 503 }),
    });
    await expect(down.client.gitToken()).rejects.toBeInstanceOf(ProxyUnavailable);
    const unreachable = new SessionClient("https://x.test", "c", () =>
      Promise.reject(new Error("dns")),
    );
    await expect(unreachable.messages()).rejects.toBeInstanceOf(ProxyUnavailable);
  });

  it("recognise the budget refusal only", () => {
    const body = JSON.stringify({
      type: "urn:shipsure:problem:model-budget-exhausted",
      limit: "workspace",
    });
    expect(budgetLimit(429, body)).toBe("workspace");
    expect(
      budgetLimit(429, JSON.stringify({ type: "urn:shipsure:problem:model-budget-exhausted" })),
    ).toBe("unknown");
    expect(budgetLimit(429, '{"message":"ThrottlingException"}')).toBeNull();
    expect(budgetLimit(429, "not json")).toBeNull();
    expect(budgetLimit(403, body)).toBeNull();
  });
});

describe("activity", () => {
  it("posts the kind to the session route", async () => {
    const proxy = fakeProxy({
      "POST /v1/session/activity": () => new Response(null, { status: 204 }),
    });
    await proxy.client.activity("reading");
    const call = proxy.calls.at(-1);
    expect(call?.path).toBe("/v1/session/activity");
    expect(call?.body).toEqual({ kind: "reading" });
  });

  it("sends changes in order, repeats an unchanged kind only after a while", async () => {
    let now = 0;
    const sent: ActivityKind[] = [];
    const r = new ActivityReporter(
      (kind) => {
        sent.push(kind);
        return Promise.resolve();
      },
      () => now,
    );
    r.report("thinking");
    r.report("reading");
    r.report("reading");
    now += ACTIVITY_REPEAT_MS - 1;
    r.report("reading");
    now += 1;
    r.report("reading");
    r.report("changing");
    r.reset();
    r.report("changing");
    await r.flushed();
    expect(sent).toEqual(["thinking", "reading", "reading", "changing", "changing"]);
  });

  it("never fails the agent when an update is lost", async () => {
    const sent: ActivityKind[] = [];
    let first = true;
    const r = new ActivityReporter((kind) => {
      if (first) {
        first = false;
        return Promise.reject(new ProxyUnavailable("down"));
      }
      sent.push(kind);
      return Promise.resolve();
    });
    r.report("thinking");
    r.report("reading");
    await expect(r.flushed()).resolves.toBeUndefined();
    expect(sent).toEqual(["reading"]);
  });
});
