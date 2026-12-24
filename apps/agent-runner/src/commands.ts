// The commands the agent may run (decision 0044 §3): install, build, test
// and lint for the template's stack, from a fixed list. No shell: each is a
// program and fixed arguments, run in a fixed directory, with a time limit
// and its output cut to a size the model can take.

import { execFile } from "node:child_process";
import { resolve } from "node:path";

export interface Command {
  readonly program: string;
  readonly args: readonly string[];
  /** Relative to the working copy. */
  readonly dir: string;
  readonly timeoutMs: number;
}

const MINUTE = 60_000;

export const COMMANDS = {
  backend_build: {
    program: "cargo",
    args: ["build", "--quiet"],
    dir: "backend",
    timeoutMs: 15 * MINUTE,
  },
  backend_test: {
    program: "cargo",
    args: ["test", "--quiet"],
    dir: "backend",
    timeoutMs: 20 * MINUTE,
  },
  backend_lint: {
    program: "cargo",
    args: ["clippy", "--quiet", "--all-targets", "--", "-D", "warnings"],
    dir: "backend",
    timeoutMs: 15 * MINUTE,
  },
  backend_format: { program: "cargo", args: ["fmt"], dir: "backend", timeoutMs: 2 * MINUTE },
  frontend_install: {
    program: "pnpm",
    args: ["install", "--reporter=silent"],
    dir: "frontend",
    timeoutMs: 10 * MINUTE,
  },
  frontend_build: { program: "pnpm", args: ["build"], dir: "frontend", timeoutMs: 10 * MINUTE },
  frontend_test: { program: "pnpm", args: ["test"], dir: "frontend", timeoutMs: 10 * MINUTE },
  frontend_typecheck: {
    program: "pnpm",
    args: ["typecheck"],
    dir: "frontend",
    timeoutMs: 5 * MINUTE,
  },
} as const satisfies Record<string, Command>;

export type CommandName = keyof typeof COMMANDS;

export const COMMAND_NAMES = Object.keys(COMMANDS) as [CommandName, ...CommandName[]];

/** The template's tests to run before a checkpoint of `changed` paths:
 * the backend's when anything under `backend/` changed, the frontend's when
 * anything under `frontend/` did, and both for anything else. */
export function checkpointTests(changed: readonly string[]): CommandName[] {
  const backend = changed.some((p) => p.startsWith("backend/"));
  const frontend = changed.some((p) => p.startsWith("frontend/"));
  const other = changed.some((p) => !p.startsWith("backend/") && !p.startsWith("frontend/"));
  const out: CommandName[] = [];
  if (backend || other) out.push("backend_test");
  if (frontend || other) out.push("frontend_test");
  return out;
}

/** Most characters of output returned to the model. */
export const MAX_OUTPUT_CHARS = 12_000;

export interface CommandResult {
  readonly name: CommandName;
  readonly ok: boolean;
  readonly exitCode: number | null;
  readonly timedOut: boolean;
  /** Standard output and error, the end kept when cut. */
  readonly output: string;
}

/** The last `max` characters, marked when cut. */
export function tail(text: string, max = MAX_OUTPUT_CHARS): string {
  return text.length <= max
    ? text
    : `[… ${String(text.length - max)} characters cut …]\n${text.slice(-max)}`;
}

/** Variables passed to commands: what a build needs, nothing the sandbox
 * holds for the platform (the model-proxy credential stays out). */
export function commandEnv(env: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const keep = [
    "PATH",
    "HOME",
    "LANG",
    "TERM",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "CARGO_TARGET_DIR",
    "CARGO_NET_OFFLINE",
    "DATABASE_URL",
    "PNPM_HOME",
    "npm_config_store_dir",
    "NEXT_TELEMETRY_DISABLED",
    "CI",
  ];
  const out: NodeJS.ProcessEnv = {};
  for (const k of keep) {
    const v = env[k];
    if (v !== undefined) out[k] = v;
  }
  out.CI = "true";
  return out;
}

export type Runner = (
  command: Command,
  cwd: string,
  env: NodeJS.ProcessEnv,
) => Promise<{
  exitCode: number | null;
  timedOut: boolean;
  output: string;
}>;

/** Run with `execFile`: no shell. */
export const execRunner: Runner = (command, cwd, env) =>
  new Promise((done) => {
    execFile(
      command.program,
      [...command.args],
      { cwd, env, timeout: command.timeoutMs, maxBuffer: 16 * 1024 * 1024, killSignal: "SIGKILL" },
      (error, stdout, stderr) => {
        const output = `${stdout}${stderr}`;
        if (error === null) {
          done({ exitCode: 0, timedOut: false, output });
          return;
        }
        const timedOut = "killed" in error && error.killed && error.signal === "SIGKILL";
        const code = typeof error.code === "number" ? error.code : null;
        done({ exitCode: code, timedOut, output });
      },
    );
  });

/** Run the command called `name` in the working copy at `root`. */
export async function runCommand(
  name: CommandName,
  root: string,
  env: NodeJS.ProcessEnv,
  runner: Runner = execRunner,
): Promise<CommandResult> {
  const command: Command = COMMANDS[name];
  const result = await runner(command, resolve(root, command.dir), commandEnv(env));
  return {
    name,
    ok: result.exitCode === 0 && !result.timedOut,
    exitCode: result.exitCode,
    timedOut: result.timedOut,
    output: tail(result.output),
  };
}
