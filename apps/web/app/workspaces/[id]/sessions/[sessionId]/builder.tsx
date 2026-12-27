"use client";
// The builder's live part (M1.7): a status strip, the chat, the preview in
// a frame and the history of changes with undo. Updates arrive over the
// API's event stream (same origin, the session cookie only), which also
// keeps the sandbox from the idle stop while the page is open. The preview
// frame comes from the preview's own origin (TM-011) and reloads after a
// new checkpoint, once the sandbox has picked it up. Every load of the frame
// goes through a fresh entry link: a reload that replaced the link before it
// set the preview cookie would leave the frame signed out.
import { type FormEvent, useCallback, useEffect, useRef, useState, useTransition } from "react";

import type { Checkpoint, Message, Session } from "@/lib/api";

import { button } from "../../../../action-form";
import { previewLink, sendMessage, stopPreview, undoCheckpoint } from "../../../../actions";

export type BuilderText = Record<
  | "builderStatus"
  | "builderStarting"
  | "builderRunning"
  | "builderStopped"
  | "builderFailed"
  | "builderLatest"
  | "chatTitle"
  | "chatLabel"
  | "chatSend"
  | "chatEmpty"
  | "chatYou"
  | "chatAgent"
  | "chatSystem"
  | "chatAgentHelp"
  | "previewTitle"
  | "previewFrame"
  | "previewReload"
  | "previewWaiting"
  | "previewStop"
  | "historyTitle"
  | "historyEmpty"
  | "historyUndo"
  | "historyUndoLabel"
  | "historyUndone"
  | "historyUndoing"
  | "historyUndoNote",
  string
>;

type State = Session["state"];

/** The sandbox fetches new commits every few seconds; reload after that. */
const RELOAD_AFTER_MS = [8000, 20000];
const secondary =
  "rounded border border-neutral-800 px-4 py-2 focus-visible:outline-2 focus-visible:outline-offset-2";

function fill(template: string, values: Record<string, string>): string {
  return template.replace(/\{(\w+)\}/g, (match, name: string) => values[name] ?? match);
}

/** Add `item` unless an item with its id is there; keep ids in order. */
function merge<T extends { id: string }>(list: T[], item: T): T[] {
  if (list.some((x) => x.id === item.id)) return list;
  return [...list, item].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

function isState(value: unknown): value is State {
  return (
    typeof value === "string" &&
    ["starting", "running", "paused", "stopped", "failed"].includes(value)
  );
}

function isMessage(v: unknown): v is Message {
  const m = v as Partial<Message> | null;
  return typeof m?.id === "string" && typeof m.content === "string" && typeof m.author === "string";
}

function isCheckpoint(v: unknown): v is Checkpoint {
  const c = v as Partial<Checkpoint> | null;
  return typeof c?.id === "string" && typeof c.summary === "string" && typeof c.kind === "string";
}

function read(event: Event): unknown {
  try {
    return JSON.parse((event as MessageEvent<string>).data);
  } catch {
    return null;
  }
}

export function Builder({
  workspace,
  session,
  initialState,
  initialMessages,
  initialCheckpoints,
  text,
}: {
  workspace: string;
  session: string;
  initialState: State;
  initialMessages: Message[];
  initialCheckpoints: Checkpoint[];
  text: BuilderText;
}) {
  const [state, setState] = useState<State>(initialState);
  const [messages, setMessages] = useState(initialMessages);
  const [checkpoints, setCheckpoints] = useState(initialCheckpoints);
  const [draft, setDraft] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [undoing, setUndoing] = useState<string | null>(null);
  const [frame, setFrame] = useState<string | null>(null);
  const [pending, start] = useTransition();

  // Load the frame through a fresh entry link (five minutes, this user only),
  // which sets the preview cookie and then shows the app.
  const enter = useCallback(async () => {
    const result = await previewLink(workspace, session);
    if (result.ok) setFrame(result.url);
    else setNotice(result.message);
  }, [workspace, session]);
  const enterRef = useRef(enter);
  useEffect(() => {
    enterRef.current = enter;
  }, [enter]);

  // Live updates from the event stream. The browser reconnects by itself;
  // repeated items are dropped by id.
  useEffect(() => {
    const known = new Set(initialCheckpoints.map((c) => c.id));
    const timers: number[] = [];
    const source = new EventSource(`/v1/workspaces/${workspace}/sessions/${session}/events`);
    source.addEventListener("session", (e) => {
      const value = read(e) as { state?: unknown } | null;
      if (isState(value?.state)) setState(value.state);
    });
    source.addEventListener("message", (e) => {
      const m = read(e);
      if (isMessage(m)) setMessages((list) => merge(list, m));
    });
    source.addEventListener("checkpoint", (e) => {
      const c = read(e);
      if (!isCheckpoint(c)) return;
      setCheckpoints((list) => merge(list, c));
      if (!known.has(c.id)) {
        known.add(c.id);
        setUndoing(null);
        for (const ms of RELOAD_AFTER_MS) {
          timers.push(window.setTimeout(() => void enterRef.current(), ms));
        }
      }
    });
    return () => {
      source.close();
      for (const id of timers) window.clearTimeout(id);
    };
  }, [workspace, session, initialCheckpoints]);

  // Once the app runs, open the preview in the frame.
  const opened = useRef(false);
  useEffect(() => {
    if (state !== "running" || opened.current) return;
    opened.current = true;
    void enterRef.current();
  }, [state]);

  const active = state === "starting" || state === "running";

  const send = (event: FormEvent) => {
    event.preventDefault();
    const content = draft.trim();
    if (!content) return;
    start(async () => {
      setNotice(null);
      const result = await sendMessage(workspace, session, content, crypto.randomUUID());
      if (result.ok) {
        setDraft("");
        setMessages((list) => merge(list, result.message));
      } else {
        setNotice(result.message);
      }
    });
  };
  const undo = (checkpoint: Checkpoint) =>
    start(async () => {
      setNotice(null);
      const result = await undoCheckpoint(workspace, session, checkpoint.id);
      if (result.ok) setUndoing(checkpoint.id);
      else setNotice(result.message ?? null);
    });
  const stop = () =>
    start(async () => {
      const result = await stopPreview(workspace, session);
      if (!result.ok && result.message) setNotice(result.message);
      else setState("stopped");
    });

  const status =
    state === "starting"
      ? text.builderStarting
      : state === "running"
        ? text.builderRunning
        : state === "failed"
          ? text.builderFailed
          : text.builderStopped;
  const latest = checkpoints.at(-1);
  const label = (c: Checkpoint) =>
    c.kind === "undo" ? fill(text.historyUndone, { summary: c.summary }) : c.summary;
  const author = (m: Message) =>
    m.author === "customer"
      ? text.chatYou
      : m.author === "agent"
        ? text.chatAgent
        : text.chatSystem;

  return (
    <div className="flex flex-col gap-4">
      <section
        aria-label={text.builderStatus}
        className="rounded border border-neutral-800 bg-neutral-50 p-3"
      >
        <p role="status" aria-live="polite">
          {status}
          {latest && (
            <span className="block text-sm text-neutral-700">
              {fill(text.builderLatest, { summary: label(latest) })}
            </span>
          )}
          {undoing && <span className="block text-sm text-neutral-700">{text.historyUndoing}</span>}
        </p>
      </section>
      {notice && (
        <p role="alert" className="text-sm text-red-800">
          {notice}
        </p>
      )}

      <div className="grid gap-6 lg:grid-cols-2">
        <section aria-labelledby="chat-title" className="flex flex-col gap-3">
          <h2 id="chat-title" className="text-xl font-semibold">
            {text.chatTitle}
          </h2>
          <p className="text-sm text-neutral-700">{text.chatAgentHelp}</p>
          {/* The log wraps the list: a role on the list itself would take
              its list semantics away from the items (axe: listitem). */}
          <div
            role="log"
            aria-live="polite"
            aria-labelledby="chat-title"
            className="max-h-96 overflow-y-auto rounded border border-neutral-300 p-3"
          >
            <ol className="flex flex-col gap-2">
              {messages.length === 0 ? (
                <li className="text-neutral-700">{text.chatEmpty}</li>
              ) : (
                messages.map((m) => (
                  <li key={m.id}>
                    <span className="font-semibold">{author(m)}:</span>{" "}
                    <span className="whitespace-pre-wrap">{m.content}</span>
                  </li>
                ))
              )}
            </ol>
          </div>
          <form onSubmit={send} className="flex flex-col gap-2">
            <label htmlFor="chat-message">{text.chatLabel}</label>
            <textarea
              id="chat-message"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              maxLength={16000}
              rows={3}
              disabled={!active}
              className="rounded border border-neutral-800 p-2"
            />
            <button
              type="submit"
              className={`w-fit ${button}`}
              disabled={pending || !active || draft.trim() === ""}
            >
              {text.chatSend}
            </button>
          </form>
        </section>

        <section aria-labelledby="preview-title" className="flex flex-col gap-3">
          <h2 id="preview-title" className="text-xl font-semibold">
            {text.previewTitle}
          </h2>
          {frame ? (
            <iframe
              key={frame}
              src={frame}
              title={text.previewFrame}
              sandbox="allow-scripts allow-same-origin allow-forms"
              referrerPolicy="no-referrer"
              className="h-96 w-full rounded border border-neutral-800 bg-white"
            />
          ) : (
            <p className="text-neutral-700">{text.previewWaiting}</p>
          )}
          <div className="flex flex-wrap gap-2">
            {frame && (
              <button type="button" className={secondary} onClick={() => void enter()}>
                {text.previewReload}
              </button>
            )}
            {active && (
              <button type="button" className={secondary} onClick={stop} disabled={pending}>
                {text.previewStop}
              </button>
            )}
          </div>

          <h2 id="history-title" className="text-xl font-semibold">
            {text.historyTitle}
          </h2>
          <p className="text-sm text-neutral-700">{text.historyUndoNote}</p>
          {checkpoints.length === 0 ? (
            <p className="text-neutral-700">{text.historyEmpty}</p>
          ) : (
            <ol aria-labelledby="history-title" className="flex flex-col gap-2">
              {[...checkpoints].reverse().map((c) => (
                <li key={c.id} className="flex flex-wrap items-center gap-3">
                  <span>{label(c)}</span>
                  {c.kind === "change" && active && (
                    <button
                      type="button"
                      className={secondary}
                      aria-label={fill(text.historyUndoLabel, { summary: c.summary })}
                      onClick={() => undo(c)}
                      disabled={pending}
                    >
                      {text.historyUndo}
                    </button>
                  )}
                </li>
              ))}
            </ol>
          )}
        </section>
      </div>
    </div>
  );
}
