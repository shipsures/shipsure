// The runner's entry point, started by the sandbox (`apps/sandbox/start.sh`).
// Settings:
// - MODEL_PROXY_URL, MODEL_TOKEN: the model proxy and the session's credential;
// - SESSION_ID, BRANCH, WEB_KIND, WORK_DIR: the session and its working copy;
// - TEMPLATE_DIR: the backend template in the sandbox image, for its rules
//   (`AGENTS.md`), protected paths and module docs (trusted; the
//   repository's own copies are not read for this);
// - AGENT_LANGUAGE: `sv` (default) or `en`.
//
// It polls the chat, works each new customer message to a reply, and in
// between brings in commits added outside the sandbox (an undo). Logs are
// JSON lines with ids and outcomes, never content.

import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

import { type BudgetState, handleRequest, proxyModel } from "./agent.js";
import { platformContext } from "./context.js";
import { execGit, pull } from "./git.js";
import { LoopGuard } from "./loop.js";
import type { Language } from "./messages.js";
import { Workspace, protectedPatterns } from "./paths.js";
import {
  ActivityReporter,
  type ChatMessage,
  ProxyUnavailable,
  SessionClient,
  SessionEnded,
} from "./proxy.js";

/** Most earlier messages given to the model with a request. */
export const HISTORY = 40;
const POLL_MS = 3_000;
const PULL_EVERY_MS = 10_000;

function setting(name: string): string {
  const v = process.env[name];
  if (v === undefined || v.length === 0) {
    throw new Error(`missing setting ${name}`);
  }
  return v;
}

function log(level: string, message: string, fields: Record<string, unknown> = {}): void {
  process.stdout.write(
    `${JSON.stringify({ level, message, session_id: process.env.SESSION_ID, component: "agent-runner", ...fields })}\n`,
  );
}

async function main(): Promise<void> {
  const base = setting("MODEL_PROXY_URL");
  const credential = setting("MODEL_TOKEN");
  const branch = setting("BRANCH");
  const webKind = setting("WEB_KIND");
  const language: Language = process.env.AGENT_LANGUAGE === "en" ? "en" : "sv";
  const template = setting("TEMPLATE_DIR");
  const rules = platformContext(
    `${template}/AGENTS.md`,
    fileURLToPath(new URL("../context/capabilities.md", import.meta.url)),
    `${template}/backend/src/modules`,
  );
  const workspace = new Workspace(
    setting("WORK_DIR"),
    protectedPatterns(readFileSync(`${template}/.platform/protected-paths.yaml`, "utf8"), webKind),
  );
  const session = new SessionClient(base, credential);
  const activity = new ActivityReporter((kind) => session.activity(kind));
  const budget: BudgetState = { limit: null };
  const model = proxyModel(base, credential, budget);
  // The credential stays with the runner: commands it runs never see it.
  delete process.env.MODEL_TOKEN;

  let chat: ChatMessage[] = await session.messages();
  let after = chat.at(-1)?.id;
  // A customer message left unanswered before the runner started.
  const pending: ChatMessage[] =
    chat.at(-1)?.author === "customer" ? [chat.at(-1) as ChatMessage] : [];
  let lastPull = 0;
  log("INFO", "agent runner ready", { messages: chat.length });

  for (;;) {
    try {
      const fresh = await session.messages(after);
      if (fresh.length > 0) {
        after = fresh.at(-1)?.id;
        chat = [...chat, ...fresh];
        pending.push(...fresh.filter((m) => m.author === "customer"));
      }
      const next = pending.shift();
      if (next !== undefined) {
        // Start from the branch as it is now (an undo may just have landed),
        // so the checkpoint's push is a fast-forward.
        const token = await session.gitToken();
        await pull(execGit, workspace.root, branch, token.token);
        budget.limit = null;
        activity.reset();
        activity.report("thinking");
        const guard = new LoopGuard();
        const upTo = chat.slice(0, chat.findIndex((m) => m.id === next.id) + 1).slice(-HISTORY);
        const started = Date.now();
        const outcome = await handleRequest({
          model,
          budget,
          guard,
          rules,
          language,
          chat: upTo,
          context: {
            workspace,
            session,
            branch,
            env: process.env,
            guard,
            request: next.id,
            finished: false,
            activity,
          },
          log: (m, f) => {
            log("WARN", m, f);
          },
        });
        log("INFO", "request handled", {
          outcome: outcome.kind,
          seconds: Math.round((Date.now() - started) / 1000),
        });
        if (outcome.kind === "ended") return;
        continue;
      }
      if (Date.now() - lastPull > PULL_EVERY_MS) {
        lastPull = Date.now();
        const token = await session.gitToken();
        if (await pull(execGit, workspace.root, branch, token.token)) {
          log("INFO", "branch brought up to date");
        }
      }
    } catch (e) {
      if (e instanceof SessionEnded) {
        log("INFO", "session ended");
        return;
      }
      log(
        "WARN",
        e instanceof ProxyUnavailable ? "model proxy unavailable" : "runner step failed",
        {
          error: e instanceof Error ? e.name : "unknown",
        },
      );
    }
    await sleep(POLL_MS);
  }
}

main().then(
  () => process.exit(0),
  (e: unknown) => {
    log("ERROR", "agent runner stopped", { error: e instanceof Error ? e.message : "unknown" });
    process.exit(1);
  },
);
