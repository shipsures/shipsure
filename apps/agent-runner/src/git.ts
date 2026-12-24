// Git in the working copy: what changed, commit, push. The GitHub token
// comes from the model proxy shortly before each push and travels in a
// header from git's environment configuration: never in a URL, a command
// line or a file (as in `apps/sandbox/start.sh`).

import { execFile } from "node:child_process";

export interface GitResult {
  readonly code: number;
  readonly stdout: string;
  readonly stderr: string;
}

export type Git = (
  args: readonly string[],
  cwd: string,
  env?: NodeJS.ProcessEnv,
) => Promise<GitResult>;

export const execGit: Git = (args, cwd, env) =>
  new Promise((done) => {
    execFile(
      "git",
      [...args],
      { cwd, env: { ...process.env, ...env }, timeout: 120_000, maxBuffer: 16 * 1024 * 1024 },
      (error, stdout, stderr) => {
        const code = error === null ? 0 : typeof error.code === "number" ? error.code : 1;
        done({ code, stdout, stderr });
      },
    );
  });

const AT = "@";
/** The agent's commit identity; the repository's history says who wrote what. */
export const AUTHOR_NAME = "Shipsure agent";
export const AUTHOR_EMAIL = `agent${AT}shipsure.invalid`;

export class GitError extends Error {
  override name = "GitError";
}

async function ok(
  git: Git,
  args: readonly string[],
  cwd: string,
  env?: NodeJS.ProcessEnv,
): Promise<string> {
  const r = await git(args, cwd, env);
  if (r.code !== 0) {
    // Never echo git's output: it may name the remote's address.
    throw new GitError(`git ${args[0] ?? ""} failed`);
  }
  return r.stdout;
}

/** Changed paths (relative, with `/`), from `git status --porcelain -z`. */
export function parseStatus(porcelain: string): string[] {
  const out: string[] = [];
  const parts = porcelain.split("\0").filter((p) => p.length > 0);
  for (let i = 0; i < parts.length; i++) {
    const entry = parts[i] ?? "";
    const code = entry.slice(0, 2);
    out.push(entry.slice(3));
    // A rename or copy is followed by its source path.
    if (code.startsWith("R") || code.startsWith("C")) {
      const source = parts[i + 1];
      if (source !== undefined) out.push(source);
      i += 1;
    }
  }
  return out;
}

export async function changedPaths(git: Git, root: string): Promise<string[]> {
  return parseStatus(
    await ok(git, ["status", "--porcelain=v1", "-z", "--untracked-files=all"], root),
  );
}

/** Put `paths` back as they are in the last commit (or remove them if new). */
export async function restore(git: Git, root: string, paths: readonly string[]): Promise<void> {
  // One path at a time: a checkout naming a path that is not in the last
  // commit would restore none of them.
  for (const path of paths) {
    const tracked = (await git(["cat-file", "-e", `HEAD:${path}`], root)).code === 0;
    if (tracked) {
      await ok(git, ["checkout", "HEAD", "--", path], root);
    } else {
      await ok(git, ["rm", "--cached", "--quiet", "--ignore-unmatch", "--", path], root);
      await ok(git, ["clean", "-f", "--quiet", "--", path], root);
    }
  }
}

/** Commit everything; returns the new commit id. */
export async function commitAll(git: Git, root: string, message: string): Promise<string> {
  await ok(git, ["add", "--all"], root);
  await ok(
    git,
    [
      "-c",
      `user.name=${AUTHOR_NAME}`,
      "-c",
      `user.email=${AUTHOR_EMAIL}`,
      "commit",
      "--quiet",
      "--no-verify",
      "-m",
      message,
    ],
    root,
  );
  return (await ok(git, ["rev-parse", "HEAD"], root)).trim();
}

/** The header git sends to GitHub with `token`. */
export function authEnv(token: string): NodeJS.ProcessEnv {
  const basic = Buffer.from(`x-access-token:${token}`).toString("base64");
  return {
    GIT_CONFIG_COUNT: "1",
    GIT_CONFIG_KEY_0: "http.extraHeader",
    GIT_CONFIG_VALUE_0: `AUTHORIZATION: basic ${basic}`,
    GIT_TERMINAL_PROMPT: "0",
  };
}

/** Push the current commit to `branch`, fast-forward only (the rulesets
 * refuse force-pushes to `work/*` anyway). */
export async function push(git: Git, root: string, branch: string, token: string): Promise<void> {
  await ok(git, ["push", "--quiet", "origin", `HEAD:refs/heads/${branch}`], root, authEnv(token));
}

/** Bring in commits added outside the sandbox (an undo), fast-forward only. */
export async function pull(
  git: Git,
  root: string,
  branch: string,
  token: string,
): Promise<boolean> {
  const fetched = await git(["fetch", "--quiet", "origin", branch], root, authEnv(token));
  if (fetched.code !== 0) return false;
  return (await git(["merge", "--ff-only", "--quiet", "FETCH_HEAD"], root)).code === 0;
}
