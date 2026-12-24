import { writeFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import {
  type Git,
  authEnv,
  changedPaths,
  commitAll,
  execGit,
  parseStatus,
  pull,
  push,
  restore,
} from "./git.js";
import { BRANCH, repo } from "./test/fixtures.js";

const AT = "@";

describe("git in the working copy", () => {
  it("parses status including renames", () => {
    expect(parseStatus(" M a.txt\0?? new/b.txt\0R  c.txt\0old-c.txt\0")).toEqual([
      "a.txt",
      "new/b.txt",
      "c.txt",
      "old-c.txt",
    ]);
    expect(parseStatus("")).toEqual([]);
  });

  it("commits, pushes and restores", async () => {
    const r = repo();
    writeFileSync(join(r.root, "frontend/index.html"), "<title>Ny</title>\n");
    writeFileSync(join(r.root, "AGENTS.md"), "changed\n");
    writeFileSync(join(r.root, "frontend/new.ts"), "x\n");
    expect((await changedPaths(execGit, r.root)).sort()).toEqual([
      "AGENTS.md",
      "frontend/index.html",
      "frontend/new.ts",
    ]);
    await restore(execGit, r.root, ["AGENTS.md", "frontend/new.ts"]);
    expect(await changedPaths(execGit, r.root)).toEqual(["frontend/index.html"]);
    const commit = await commitAll(execGit, r.root, "Ändrade titeln\n\nChanged the title.");
    expect(commit).toMatch(/^[0-9a-f]{40}$/);
    await push(execGit, r.root, BRANCH, "ghs_fake");
    expect(r.remoteHead()).toBe(commit);
    expect(await pull(execGit, r.root, BRANCH, "ghs_fake")).toBe(true);
  });

  it("keeps the token out of the command line", async () => {
    const seen: (readonly string[])[] = [];
    const fake: Git = (args) => {
      seen.push(args);
      return Promise.resolve({ code: 0, stdout: "", stderr: "" });
    };
    await push(fake, "/w", BRANCH, "ghs_secret_token");
    expect(seen.flat().join(" ")).not.toContain("ghs_secret_token");
    const env = authEnv("ghs_secret_token");
    expect(env.GIT_CONFIG_VALUE_0).not.toContain("ghs_secret_token");
    expect(
      Buffer.from((env.GIT_CONFIG_VALUE_0 ?? "").split(" ").at(-1) ?? "", "base64").toString(),
    ).toBe("x-access-token:ghs_secret_token");
  });

  it("does not echo git's output in errors", async () => {
    const fake: Git = () =>
      Promise.resolve({
        code: 1,
        stdout: "",
        stderr: `fatal: https://x-access-token:ghs_secret${AT}github.com`,
      });
    await expect(push(fake, "/w", BRANCH, "t")).rejects.toThrow(/^git push failed$/);
  });
});
