// Paths inside the session's working copy (decision 0044 §3; TM-002).
// Every file tool resolves its path here. A path that leaves the working
// copy, goes through `.git`, or follows a link out of it is refused, and
// the template's protected paths are read-only: the agent may not change
// them before the safety gate exists (Phase 3).

import { realpathSync } from "node:fs";
import { isAbsolute, normalize, relative, resolve, sep } from "node:path";

import { parse } from "yaml";

export class PathError extends Error {
  override name = "PathError";

  /** True when the path is valid but protected. */
  readonly protectedPath: boolean;

  constructor(message: string, options: { protectedPath?: boolean } = {}) {
    super(message);
    this.protectedPath = options.protectedPath ?? false;
  }
}

/** The protected paths for a web kind, from `.platform/protected-paths.yaml`. */
export function protectedPatterns(yamlText: string, webKind: string): string[] {
  const doc: unknown = parse(yamlText);
  if (typeof doc !== "object" || doc === null) {
    throw new PathError("protected-paths.yaml is not a mapping");
  }
  const lists = doc as Record<string, unknown>;
  const list = (key: string): string[] => {
    const value = lists[key];
    if (value === undefined) return [];
    if (!Array.isArray(value) || !value.every((v) => typeof v === "string")) {
      throw new PathError(`protected-paths.yaml: ${key} is not a list of paths`);
    }
    return value;
  };
  return [...list("always"), ...(webKind === "server" ? list("when_web_kind_server") : [])];
}

/** Whether `path` (relative, with `/`) matches `pattern`: a directory
 * prefix ending in `/`, an exact path, or a glob with `*` (one segment)
 * and `**` (any number of segments). */
export function matches(pattern: string, path: string): boolean {
  if (pattern.endsWith("/")) {
    return path.startsWith(pattern) || path === pattern.slice(0, -1);
  }
  if (!pattern.includes("*")) {
    return path === pattern;
  }
  let re = "";
  for (let i = 0; i < pattern.length; i++) {
    const c = pattern.charAt(i);
    if (c === "*" && pattern.charAt(i + 1) === "*") {
      // `**/` is zero or more whole segments.
      if (pattern.charAt(i + 2) === "/") {
        re += "(?:[^/]+/)*";
        i += 2;
      } else {
        re += ".*";
        i += 1;
      }
    } else if (c === "*") {
      re += "[^/]*";
    } else {
      re += c.replace(/[.+?^${}()|[\]\\]/g, "\\$&");
    }
  }
  return new RegExp(`^${re}$`).test(path);
}

/** A working copy and its rules. */
export class Workspace {
  readonly root: string;
  readonly protected: readonly string[];

  constructor(root: string, protectedPaths: readonly string[]) {
    this.root = realpathSync(root);
    this.protected = protectedPaths;
  }

  /** The relative path (with `/`) of `input`, if it is inside the working
   * copy and not under `.git`. */
  relative(input: string): string {
    if (input.length === 0 || input.length > 500 || input.includes("\0")) {
      throw new PathError("invalid path");
    }
    if (isAbsolute(input)) {
      throw new PathError("paths are relative to the app");
    }
    const full = resolve(this.root, normalize(input));
    const rel = relative(this.root, full);
    if (rel === "" || rel.startsWith("..") || isAbsolute(rel)) {
      throw new PathError("the path is outside the app");
    }
    const posix = rel.split(sep).join("/");
    if (posix === ".git" || posix.startsWith(".git/") || posix.includes("/.git/")) {
      throw new PathError("the repository's history is not a file");
    }
    return posix;
  }

  /** The absolute path of `input`, checked against links leaving the
   * working copy (for an existing file or its nearest existing parent). */
  absolute(input: string): string {
    const rel = this.relative(input);
    const full = resolve(this.root, rel);
    let probe = full;
    for (;;) {
      try {
        const real = realpathSync(probe);
        const r = relative(this.root, real);
        if (r.startsWith("..") || isAbsolute(r)) {
          throw new PathError("the path leads outside the app");
        }
        break;
      } catch (e) {
        if (e instanceof PathError) throw e;
        const parent = resolve(probe, "..");
        if (parent === probe) break;
        probe = parent;
      }
    }
    return full;
  }

  /** Whether `rel` is protected (read-only for the agent). */
  isProtected(rel: string): boolean {
    return this.protected.some((p) => matches(p, rel));
  }

  /** The absolute path of `input` for writing; refused when protected. */
  writable(input: string): string {
    const rel = this.relative(input);
    if (this.isProtected(rel)) {
      throw new PathError(
        `${rel} is protected and cannot be changed yet (a reviewer must approve such changes, and there are none yet). Do not try again: change the feature without it, or tell the customer what is not possible yet.`,
        { protectedPath: true },
      );
    }
    return this.absolute(input);
  }
}
