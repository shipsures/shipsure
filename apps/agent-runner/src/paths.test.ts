import { mkdirSync, mkdtempSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { PathError, Workspace, matches, protectedPatterns } from "./paths.js";
import { TEMPLATE_PROTECTED } from "./test/fixtures.js";

function workspace(webKind = "static"): Workspace {
  const root = mkdtempSync(join(tmpdir(), "paths-"));
  mkdirSync(join(root, "frontend"));
  writeFileSync(join(root, "frontend", "index.html"), "x");
  return new Workspace(root, protectedPatterns(TEMPLATE_PROTECTED, webKind));
}

describe("paths inside the app", () => {
  it("accepts relative paths inside and normalises them", () => {
    const w = workspace();
    expect(w.relative("frontend/index.html")).toBe("frontend/index.html");
    expect(w.relative("./frontend/../frontend/src/a.ts")).toBe("frontend/src/a.ts");
  });

  it.each([
    "../outside.txt",
    "frontend/../../outside",
    "/etc/passwd",
    "",
    ".",
    ".git/config",
    "frontend/.git/hooks/pre-commit",
    ".git",
    "a\0b",
    "x".repeat(501),
  ])("refuses %j", (p) => {
    expect(() => workspace().relative(p)).toThrow(PathError);
  });

  it("refuses a link that leads outside the app, for reading and writing", () => {
    const w = workspace();
    symlinkSync("/etc", join(w.root, "frontend", "etc"));
    expect(() => w.absolute("frontend/etc/hosts")).toThrow(PathError);
    expect(() => w.writable("frontend/etc/new-file")).toThrow(PathError);
  });
});

describe("protected paths (template, docs/plan/07)", () => {
  it("are read-only for the agent", () => {
    const w = workspace();
    for (const p of [
      "AGENTS.md",
      "platform.yaml",
      "Dockerfile",
      ".platform/protected-paths.yaml",
      "backend/src/modules/auth/mod.rs",
      "backend/migrations/0002_x.sql",
    ]) {
      expect(w.isProtected(p), p).toBe(true);
      expect(() => w.writable(p), p).toThrow(/protected/);
    }
    expect(w.isProtected("backend/src/features/todo.rs")).toBe(false);
    expect(w.isProtected("frontend/src/App.tsx")).toBe(false);
  });

  it("add the Next.js server files for a server frontend only", () => {
    const server = workspace("server");
    for (const p of [
      "frontend/next.config.ts",
      "frontend/proxy.ts",
      "frontend/app/api/x/route.ts",
      "frontend/app/actions.ts",
      "frontend/lib/session.ts",
    ]) {
      expect(server.isProtected(p), p).toBe(true);
      expect(workspace("static").isProtected(p), p).toBe(false);
    }
  });

  it("match globs by segment", () => {
    expect(matches("frontend/**/route.*", "frontend/route.ts")).toBe(true);
    expect(matches("frontend/**/route.*", "frontend/app/a/b/route.tsx")).toBe(true);
    expect(matches("frontend/**/route.*", "frontend/app/router.ts")).toBe(false);
    expect(matches("frontend/next.config.*", "frontend/next.config.mjs")).toBe(true);
    expect(matches("frontend/next.config.*", "frontend/sub/next.config.mjs")).toBe(false);
    expect(matches("backend/migrations/", "backend/migrations")).toBe(true);
    expect(matches("AGENTS.md", "docs/AGENTS.md")).toBe(false);
  });

  it("refuse a malformed list", () => {
    expect(() => protectedPatterns("always: 3", "static")).toThrow(PathError);
    expect(() => protectedPatterns("- a", "static")).not.toThrow();
    expect(() => protectedPatterns("", "static")).toThrow(PathError);
  });
});
