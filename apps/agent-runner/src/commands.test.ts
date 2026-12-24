import { describe, expect, it } from "vitest";

import {
  COMMANDS,
  COMMAND_NAMES,
  MAX_OUTPUT_CHARS,
  type Runner,
  checkpointTests,
  commandEnv,
  runCommand,
  tail,
} from "./commands.js";

describe("the fixed commands (0044 §3)", () => {
  it("are programs with fixed arguments, never a shell", () => {
    for (const name of COMMAND_NAMES) {
      const c = COMMANDS[name];
      expect(["cargo", "pnpm"]).toContain(c.program);
      expect(["backend", "frontend"]).toContain(c.dir);
      expect(c.args.join(" ")).not.toMatch(/[;&|`$<>]/);
    }
  });

  it("run in their directory without the platform's credential", async () => {
    const seen: { program: string; cwd: string; env: NodeJS.ProcessEnv }[] = [];
    const runner: Runner = (command, cwd, env) => {
      seen.push({ program: command.program, cwd, env });
      return Promise.resolve({ exitCode: 1, timedOut: false, output: "boom" });
    };
    const r = await runCommand(
      "backend_test",
      "/w",
      { PATH: "/bin", MODEL_TOKEN: "secret", AWS_SECRET: "x", HTTPS_PROXY: "http://p:3128" },
      runner,
    );
    expect(r).toMatchObject({ name: "backend_test", ok: false, exitCode: 1, output: "boom" });
    expect(seen[0]?.cwd).toBe("/w/backend");
    expect(seen[0]?.env.MODEL_TOKEN).toBeUndefined();
    expect(seen[0]?.env.AWS_SECRET).toBeUndefined();
    expect(seen[0]?.env.HTTPS_PROXY).toBe("http://p:3128");
    expect(seen[0]?.env.CI).toBe("true");
  });

  it("count a timeout as a failure", async () => {
    const runner: Runner = () => Promise.resolve({ exitCode: 0, timedOut: true, output: "" });
    expect((await runCommand("frontend_build", "/w", {}, runner)).ok).toBe(false);
  });

  it("keep the end of long output", () => {
    const long = "a".repeat(MAX_OUTPUT_CHARS) + "THE END";
    const cut = tail(long);
    expect(cut.endsWith("THE END")).toBe(true);
    expect(cut.length).toBeLessThan(MAX_OUTPUT_CHARS + 100);
    expect(tail("short")).toBe("short");
    expect(
      commandEnv({
        HOME: "/h",
        CC: "clang",
        CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER: "clang",
        RUSTUP_TOOLCHAIN: "1.100.1",
        MODEL_TOKEN: "s",
        MODEL_PROXY_URL: "https://m",
        GITHUB_TOKEN: "t",
        AWS_SECRET_ACCESS_KEY: "k",
        DB_PASSWORD: "p",
        API_KEY: "a",
      }),
    ).toEqual({
      HOME: "/h",
      CC: "clang",
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER: "clang",
      RUSTUP_TOOLCHAIN: "1.100.1",
      CI: "true",
    });
  });
});

describe("tests before a checkpoint", () => {
  it("cover what changed", () => {
    expect(checkpointTests(["frontend/index.html"])).toEqual(["frontend_test"]);
    expect(checkpointTests(["backend/src/features/todo.rs", "backend/tests/todo.rs"])).toEqual([
      "backend_test",
    ]);
    expect(checkpointTests(["backend/src/a.rs", "frontend/src/b.ts"])).toEqual([
      "backend_test",
      "frontend_test",
    ]);
    expect(checkpointTests(["README.md"])).toEqual(["backend_test", "frontend_test"]);
  });
});
