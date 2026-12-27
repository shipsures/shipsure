import { existsSync, readFileSync, symlinkSync } from "node:fs";
import { join } from "node:path";

import { MockLanguageModelV4, convertArrayToReadableStream } from "ai/test";
import { describe, expect, it } from "vitest";

import { handleRequest } from "./agent.js";
import { execRunner } from "./commands.js";
import { LoopGuard } from "./loop.js";
import { ActivityReporter, type ActivityKind } from "./proxy.js";
import { Workspace, protectedPatterns } from "./paths.js";
import { BRANCH, TEMPLATE_PROTECTED, fakeProxy, repo } from "./test/fixtures.js";
import { MAX_READ_BYTES, MAX_WRITE_BYTES } from "./tools.js";

const usage = {
  inputTokens: { total: 1, noCache: 1, cacheRead: undefined, cacheWrite: undefined },
  outputTokens: { total: 1, text: 1, reasoning: undefined },
};

function call(id: string, toolName: string, input: unknown) {
  return {
    stream: convertArrayToReadableStream([
      { type: "stream-start" as const, warnings: [] },
      { type: "tool-call" as const, toolCallId: id, toolName, input: JSON.stringify(input) },
      {
        type: "finish" as const,
        finishReason: { unified: "tool-calls" as const, raw: "tool_use" },
        usage,
      },
    ]),
  };
}

/** Run scripted tool calls; returns each tool result the model received. */
async function results(
  calls: [string, unknown][],
  files: Record<string, string> = {},
  prepare?: (root: string) => void,
) {
  const r = repo(files);
  prepare?.(r.root);
  const proxy = fakeProxy();
  const guard = new LoopGuard();
  const model = new MockLanguageModelV4({
    doStream: [
      ...calls.map(([name, input], i) => call(`c${String(i)}`, name, input)),
      call("end", "reply_to_customer", { message: "ok" }),
    ],
  });
  await handleRequest({
    model,
    budget: { limit: null },
    guard,
    rules: "",
    language: "sv",
    chat: [{ id: "msg_1", author: "customer", content: "x", created_at: "" }],
    context: {
      workspace: new Workspace(r.root, protectedPatterns(TEMPLATE_PROTECTED, "static")),
      session: proxy.client,
      branch: BRANCH,
      env: {},
      guard,
      request: "msg_1",
      finished: false,
    },
  });
  const prompt = model.doStreamCalls.at(-1)?.prompt ?? [];
  const outputs = prompt
    .filter((m) => m.role === "tool")
    .flatMap((m) => m.content)
    .map((p) => ("output" in p ? (p.output as { value?: unknown }).value : undefined));
  return { r, outputs, proxy };
}

describe("file tools", () => {
  it("list, search and read inside the app, skipping generated folders", async () => {
    const { outputs } = await results(
      [
        ["list_files", {}],
        ["list_files", { dir: "frontend" }],
        ["search_files", { text: "features" }],
        ["read_file", { path: "frontend/big.txt" }],
        ["read_file", { path: "AGENTS.md" }],
        ["read_file", { path: "frontend/missing.txt" }],
        ["list_files", { dir: "../.." }],
      ],
      {
        "frontend/node_modules/x/index.js": "features",
        "frontend/big.txt": "a".repeat(MAX_READ_BYTES + 10),
      },
    );
    const all = outputs[0] as { files: string[] };
    expect(all.files).toContain("backend/src/features/mod.rs");
    expect(all.files.some((f) => f.includes("node_modules") || f.startsWith(".git/"))).toBe(false);
    expect((outputs[1] as { files: string[] }).files).toEqual([
      "frontend/big.txt",
      "frontend/index.html",
    ]);
    expect(outputs[2]).toEqual({
      hits: [{ path: "backend/src/features/mod.rs", line: 1, text: "// features" }],
      truncated: false,
    });
    expect(outputs[3]).toMatchObject({ truncated: true });
    expect((outputs[3] as { content: string }).content).toHaveLength(MAX_READ_BYTES);
    expect(outputs[4]).toMatchObject({ path: "AGENTS.md", protected: true });
    expect(outputs[5]).toEqual({ error: "no such file" });
    expect(outputs[6]).toEqual({ error: "the path is outside the app" });
  });

  it("write and delete only what is not protected", async () => {
    const { r, outputs } = await results([
      ["write_file", { path: "frontend/src/new/App.tsx", content: "export {};\n" }],
      ["write_file", { path: "frontend/huge.txt", content: "a".repeat(MAX_WRITE_BYTES + 1) }],
      ["delete_file", { path: "frontend/index.html" }],
      ["delete_file", { path: "backend/src/modules/auth.rs" }],
      ["delete_file", { path: "frontend" }],
    ]);
    expect(outputs[0]).toEqual({ written: "frontend/src/new/App.tsx" });
    expect(existsSync(join(r.root, "frontend/src/new/App.tsx"))).toBe(true);
    expect(outputs[1]).toEqual({ error: "the file is too large" });
    expect(outputs[2]).toEqual({ deleted: "frontend/index.html" });
    expect(outputs[3]).toMatchObject({ error: expect.stringContaining("protected") as unknown });
    expect(existsSync(join(r.root, "backend/src/modules/auth.rs"))).toBe(true);
    expect(outputs[4]).toEqual({ error: "that is not a file" });
  });

  it("edit part of a file and write a long file in parts", async () => {
    const { r, outputs } = await results(
      [
        [
          "edit_file",
          { path: "frontend/page.tsx", old_text: "Hej", new_text: "Hej och välkommen" },
        ],
        ["edit_file", { path: "frontend/page.tsx", old_text: "saknas", new_text: "x" }],
        ["edit_file", { path: "frontend/twice.txt", old_text: "a", new_text: "b" }],
        ["edit_file", { path: "frontend/nothing.txt", old_text: "a", new_text: "b" }],
        ["edit_file", { path: "backend/src/modules/auth.rs", old_text: "auth", new_text: "x" }],
        ["write_file", { path: "frontend/long.ts", content: "export const a = 1;\n" }],
        ["append_to_file", { path: "frontend/long.ts", content: "export const b = 2;\n" }],
        ["append_to_file", { path: "frontend/new/part.ts", content: "export {};\n" }],
        ["append_to_file", { path: "backend/src/modules/auth.rs", content: "// x\n" }],
        ["append_to_file", { path: "frontend/long.ts", content: "a".repeat(MAX_WRITE_BYTES) }],
      ],
      {
        "frontend/page.tsx": "<h1>Hej</h1>\n",
        "frontend/twice.txt": "a a\n",
        "backend/src/modules/auth.rs": "// auth\n",
      },
    );
    expect(outputs[0]).toEqual({ edited: "frontend/page.tsx" });
    expect(readFileSync(join(r.root, "frontend/page.tsx"), "utf8")).toBe(
      "<h1>Hej och välkommen</h1>\n",
    );
    expect(outputs[1]).toEqual({ error: expect.stringContaining("not found") as unknown });
    expect(outputs[2]).toEqual({ error: expect.stringContaining("more than once") as unknown });
    expect(outputs[3]).toEqual({ error: "no such file" });
    expect(outputs[4]).toMatchObject({ error: expect.stringContaining("protected") as unknown });
    expect(outputs[6]).toEqual({ appended: "frontend/long.ts" });
    expect(readFileSync(join(r.root, "frontend/long.ts"), "utf8")).toBe(
      "export const a = 1;\nexport const b = 2;\n",
    );
    expect(outputs[7]).toEqual({ appended: "frontend/new/part.ts" });
    expect(outputs[8]).toMatchObject({ error: expect.stringContaining("protected") as unknown });
    expect(readFileSync(join(r.root, "backend/src/modules/auth.rs"), "utf8")).toBe("// auth\n");
    expect(outputs[9]).toEqual({ error: "the file is too large" });
  });

  it("refuse to follow a link out of the app", async () => {
    const { outputs } = await results(
      [
        ["read_file", { path: "frontend/etc/hosts" }],
        ["write_file", { path: "frontend/etc/evil", content: "x" }],
        ["append_to_file", { path: "frontend/etc/evil", content: "x" }],
        ["edit_file", { path: "frontend/etc/hosts", old_text: "localhost", new_text: "x" }],
      ],
      {},
      (root) => {
        symlinkSync("/etc", join(root, "frontend", "etc"));
      },
    );
    expect(outputs[0]).toEqual({ error: "the path leads outside the app" });
    expect(outputs[1]).toEqual({ error: "the path leads outside the app" });
    expect(outputs[2]).toEqual({ error: "the path leads outside the app" });
    expect(outputs[3]).toEqual({ error: "the path leads outside the app" });
  });

  it("finish without changes just replies", async () => {
    const { proxy } = await results([
      ["finish_change", { summary: "s", technical_summary: "t", reply: "Inget behövde ändras." }],
    ]);
    expect(proxy.calls.map((c) => c.path)).toEqual(["/v1/session/messages"]);
    expect(proxy.calls[0]?.body).toEqual({
      content: "Inget behövde ändras.",
      client_key: "msg_1-reply",
    });
  });
});

describe("the real command runner", () => {
  it("reports exit codes, output and timeouts without a shell", async () => {
    const ok = await execRunner(
      {
        program: process.execPath,
        args: ["-e", "console.log('hej')"],
        dir: ".",
        timeoutMs: 10_000,
      },
      ".",
      process.env,
    );
    expect(ok).toEqual({ exitCode: 0, timedOut: false, output: "hej\n" });
    const bad = await execRunner(
      {
        program: process.execPath,
        args: ["-e", "console.error('nej');process.exit(3)"],
        dir: ".",
        timeoutMs: 10_000,
      },
      ".",
      process.env,
    );
    expect(bad).toMatchObject({ exitCode: 3, timedOut: false, output: "nej\n" });
    const slow = await execRunner(
      {
        program: process.execPath,
        args: ["-e", "setTimeout(()=>{},5000)"],
        dir: ".",
        timeoutMs: 200,
      },
      ".",
      process.env,
    );
    expect(slow.timedOut).toBe(true);
    const shell = await execRunner(
      {
        program: process.execPath,
        args: ["-e", "console.log(process.argv[1])", "$(echo injected)"],
        dir: ".",
        timeoutMs: 10_000,
      },
      ".",
      process.env,
    );
    expect(shell.output).toBe("$(echo injected)\n");
  });
});

describe("activity", () => {
  it("tells the builder what each tool is doing", async () => {
    const r = repo();
    const proxy = fakeProxy();
    const guard = new LoopGuard();
    const sent: ActivityKind[] = [];
    const activity = new ActivityReporter((kind) => {
      sent.push(kind);
      return Promise.resolve();
    });
    const model = new MockLanguageModelV4({
      doStream: [
        call("a", "list_files", {}),
        call("b", "read_file", { path: "frontend/index.html" }),
        call("c", "write_file", { path: "frontend/index.html", content: "<title>Ny</title>\n" }),
        call("end", "reply_to_customer", { message: "ok" }),
      ],
    });
    await handleRequest({
      model,
      budget: { limit: null },
      guard,
      rules: "",
      language: "sv",
      chat: [{ id: "msg_1", author: "customer", content: "x", created_at: "" }],
      context: {
        workspace: new Workspace(r.root, protectedPatterns(TEMPLATE_PROTECTED, "static")),
        session: proxy.client,
        branch: BRANCH,
        env: {},
        guard,
        request: "msg_1",
        finished: false,
        activity,
      },
    });
    await activity.flushed();
    expect(sent).toEqual(["reading", "changing"]);
  });
});
