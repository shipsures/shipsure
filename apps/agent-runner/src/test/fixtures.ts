// Test helpers: a real working copy with a bare remote, the template's
// protected paths, and a fake model proxy behind a real SessionClient.

import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

import { EventStreamCodec } from "@smithy/eventstream-codec";
import { fromUtf8, toUtf8 } from "@smithy/util-utf8";

import { SessionClient } from "../proxy.js";

export const TEMPLATE_PROTECTED = readFileSync(
  new URL(
    "../../../../templates/backend-rust-actix/.platform/protected-paths.yaml",
    import.meta.url,
  ),
  "utf8",
);

export const BRANCH = "work/ses_test";

function git(args: string[], cwd: string): string {
  return execFileSync("git", args, {
    cwd,
    encoding: "utf8",
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: "1" },
  });
}

export interface Repo {
  readonly root: string;
  readonly remote: string;
  head(): string;
  remoteHead(): string;
}

/** A working copy on `BRANCH` with a bare remote it can push to. */
export function repo(files: Record<string, string> = {}): Repo {
  const base = mkdtempSync(join(tmpdir(), "runner-"));
  const remote = join(base, "remote.git");
  const root = join(base, "app");
  git(["init", "--quiet", "--bare", remote], base);
  mkdirSync(root);
  git(["init", "--quiet", "-b", BRANCH], root);
  const all: Record<string, string> = {
    "AGENTS.md": "# Rules\n",
    ".platform/protected-paths.yaml": TEMPLATE_PROTECTED,
    "backend/src/modules/auth.rs": "// auth\n",
    "backend/src/features/mod.rs": "// features\n",
    "frontend/index.html": "<title>App</title>\n",
    ...files,
  };
  for (const [path, content] of Object.entries(all)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), content);
  }
  git(["add", "--all"], root);
  git(["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "start"], root);
  git(["remote", "add", "origin", remote], root);
  git(["push", "--quiet", "origin", `HEAD:refs/heads/${BRANCH}`], root);
  return {
    root,
    remote,
    head: () => git(["rev-parse", "HEAD"], root).trim(),
    remoteHead: () => git(["rev-parse", BRANCH], remote).trim(),
  };
}

export interface Call {
  readonly method: string;
  readonly path: string;
  readonly auth: string | null;
  readonly body: unknown;
}

/** A fake model proxy: records calls and answers the session routes. */
export function fakeProxy(answers: Partial<Record<string, () => Response>> = {}) {
  const calls: Call[] = [];
  const fetchFn: typeof fetch = (input, init) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input.href : input.url,
    );
    const method = init?.method ?? "GET";
    const headers = new Headers(init?.headers);
    const raw = typeof init?.body === "string" ? init.body : undefined;
    calls.push({
      method,
      path: url.pathname + url.search,
      auth: headers.get("authorization"),
      body: raw === undefined ? undefined : (JSON.parse(raw) as unknown),
    });
    const key = `${method} ${url.pathname}`;
    const custom = answers[key];
    if (custom !== undefined) return Promise.resolve(custom());
    if (key === "POST /v1/session/git-token") {
      return Promise.resolve(Response.json({ token: "ghs_fake", use_for_seconds: 3000 }));
    }
    if (key === "POST /v1/session/messages") {
      return Promise.resolve(
        Response.json(
          { id: "msg_reply", author: "agent", content: "x", created_at: "2026-12-24T00:00:00Z" },
          { status: 201 },
        ),
      );
    }
    if (key === "POST /v1/session/checkpoints")
      return Promise.resolve(new Response(null, { status: 202 }));
    if (key === "GET /v1/session/messages") return Promise.resolve(Response.json([]));
    if (key === "POST /v1/session/activity")
      return Promise.resolve(new Response(null, { status: 204 }));
    return Promise.resolve(new Response("not found", { status: 404 }));
  };
  return {
    calls,
    fetchFn,
    client: new SessionClient("https://models.example.test", "v1.model.cred", fetchFn),
  };
}

/** A ConverseStream answer as Bedrock sends it: one event-stream message
 * per event (what the model proxy passes through unchanged). */
export function eventStream(events: [string, unknown][]): Response {
  const codec = new EventStreamCodec(toUtf8, fromUtf8);
  const frames = events.map(([type, payload]) =>
    codec.encode({
      headers: {
        ":message-type": { type: "string", value: "event" },
        ":event-type": { type: "string", value: type },
        ":content-type": { type: "string", value: "application/json" },
      },
      body: fromUtf8(JSON.stringify(payload)),
    }),
  );
  const total = frames.reduce((n, f) => n + f.length, 0);
  const all = new Uint8Array(total);
  let at = 0;
  for (const f of frames) {
    all.set(f, at);
    at += f.length;
  }
  return new Response(all, { headers: { "content-type": "application/vnd.amazon.eventstream" } });
}

/** A streamed answer that calls one tool. */
export function toolUseStream(id: string, name: string, input: unknown): Response {
  return eventStream([
    ["messageStart", { role: "assistant" }],
    ["contentBlockStart", { contentBlockIndex: 0, start: { toolUse: { toolUseId: id, name } } }],
    [
      "contentBlockDelta",
      { contentBlockIndex: 0, delta: { toolUse: { input: JSON.stringify(input) } } },
    ],
    ["contentBlockStop", { contentBlockIndex: 0 }],
    ["messageStop", { stopReason: "tool_use" }],
    [
      "metadata",
      { usage: { inputTokens: 10, outputTokens: 5, totalTokens: 15 }, metrics: { latencyMs: 1 } },
    ],
  ]);
}
