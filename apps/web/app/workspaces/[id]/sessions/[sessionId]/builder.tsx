"use client";
// The builder's live part (M1.7): the chat with the assistant's progress,
// the preview in a frame with its status, and the history of changes with
// undo. Updates arrive over the API's event stream (same origin, the
// session cookie only), which also keeps the sandbox from the idle stop
// while the page is open. The progress line shows what the agent says it
// is doing (decision 0052), in plain words only. The preview frame comes
// from the preview's own origin (TM-011) and reloads after a new
// checkpoint, once the sandbox has picked it up. Every load of the frame
// goes through a fresh entry link: a reload that replaced the link before
// it set the preview cookie would leave the frame signed out.
import {
  type FormEvent,
  type KeyboardEvent,
  useCallback,
  useEffect,
  useRef,
  useState,
  useTransition,
} from "react";

import type { Checkpoint, Message, Session } from "@/lib/api";

import { previewLink, sendMessage, stopPreview, undoCheckpoint } from "../../../../actions";
import { primary, secondary } from "../../../../ui";
import {
  ACTIVITY_KINDS,
  type Activity,
  type ActivityKind,
  STALE_AFTER_MS,
  elapsed,
  isActivity,
} from "./progress";

export type BuilderText = Record<
  | "builderStatus"
  | "builderStarting"
  | "builderRunning"
  | "builderStopped"
  | "builderFailed"
  | "builderLatest"
  | "startingElapsed"
  | "chatTitle"
  | "chatLabel"
  | "chatSend"
  | "chatSending"
  | "chatEmpty"
  | "chatYou"
  | "chatAgent"
  | "chatSystem"
  | "chatAgentHelp"
  | "chatPlaceholder"
  | "chatHint"
  | "chatCount"
  | "activityTitle"
  | "activityWaiting"
  | "activityThinking"
  | "activityReading"
  | "activityChanging"
  | "activityChecking"
  | "activitySaving"
  | "activityStill"
  | "activityElapsed"
  | "stepThinking"
  | "stepReading"
  | "stepChanging"
  | "stepChecking"
  | "stepSaving"
  | "previewTitle"
  | "previewFrame"
  | "previewReload"
  | "previewReloadShort"
  | "previewWaiting"
  | "previewStop"
  | "previewStopShort"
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
/** Show the character count once a message is this long. */
const COUNT_FROM = 12_000;

const STEP: Record<ActivityKind, { now: keyof BuilderText; short: keyof BuilderText }> = {
  thinking: { now: "activityThinking", short: "stepThinking" },
  reading: { now: "activityReading", short: "stepReading" },
  changing: { now: "activityChanging", short: "stepChanging" },
  checking: { now: "activityChecking", short: "stepChecking" },
  saving: { now: "activitySaving", short: "stepSaving" },
};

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

/** A clock for the elapsed times, ticking once a second while `on`. */
function useClock(on: boolean): number {
  const [now, setNow] = useState(0);
  useEffect(() => {
    if (!on) return;
    const tick = () => setNow(Date.now());
    const first = window.setTimeout(tick, 0);
    const timer = window.setInterval(tick, 1000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(timer);
    };
  }, [on]);
  return now;
}

/** The assistant's progress while a message waits for its reply. */
function Working({
  text,
  since,
  activity,
  seen,
  now,
}: {
  text: BuilderText;
  since: string;
  activity: Activity | null;
  seen: ReadonlySet<ActivityKind>;
  now: number;
}) {
  const sinceMs = Date.parse(since);
  const lastSign = activity ? Date.parse(activity.since) : sinceMs;
  const stale = now > 0 && now - lastSign > STALE_AFTER_MS;
  const line = stale
    ? text.activityStill
    : activity
      ? text[STEP[activity.kind].now]
      : text.activityWaiting;
  return (
    <div className="rounded-xl border border-signal/60 bg-signal-tint px-4 py-3">
      <div aria-live="polite" className="flex flex-col gap-0.5">
        <p className="flex items-center gap-2.5 text-sm font-semibold text-signal-ink">
          <span
            aria-hidden="true"
            className="size-2.5 shrink-0 animate-signal rounded-full bg-signal"
          />
          {text.activityTitle}
        </p>
        <p className="text-sm text-ink">{line}</p>
      </div>
      <ol aria-hidden="true" className="mt-3 grid grid-cols-5 gap-1.5">
        {ACTIVITY_KINDS.map((kind) => {
          const current = activity?.kind === kind && !stale;
          return (
            <li key={kind} className="flex flex-col gap-1">
              <span
                className={`h-1 rounded-full ${current ? "animate-signal bg-signal" : seen.has(kind) ? "bg-signal/55" : "bg-signal/15"}`}
              />
              <span
                className={`truncate text-[0.6875rem] text-signal-ink ${current ? "font-semibold" : ""}`}
              >
                {text[STEP[kind].short]}
              </span>
            </li>
          );
        })}
      </ol>
      {now > 0 && Number.isFinite(sinceMs) && (
        <p aria-hidden="true" className="mt-2 text-xs tabular-nums text-signal-ink/80">
          {fill(text.activityElapsed, { time: elapsed(now - sinceMs) })}
        </p>
      )}
    </div>
  );
}

export function Builder({
  workspace,
  session,
  initialState,
  createdAt,
  initialMessages,
  initialCheckpoints,
  text,
}: {
  workspace: string;
  session: string;
  initialState: State;
  createdAt: string;
  initialMessages: Message[];
  initialCheckpoints: Checkpoint[];
  text: BuilderText;
}) {
  const [state, setState] = useState<State>(initialState);
  const [messages, setMessages] = useState(initialMessages);
  const [checkpoints, setCheckpoints] = useState(initialCheckpoints);
  const [activity, setActivity] = useState<Activity | null>(null);
  const [seen, setSeen] = useState<{ request: string; kinds: Set<ActivityKind> }>({
    request: "",
    kinds: new Set(),
  });
  const [draft, setDraft] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [undoing, setUndoing] = useState<string | null>(null);
  const [frame, setFrame] = useState<string | null>(null);
  const [pending, start] = useTransition();
  const logRef = useRef<HTMLDivElement>(null);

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
    source.addEventListener("activity", (e) => {
      const value = read(e);
      setActivity(isActivity(value) ? value : null);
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

  // Keep the newest message in view, also when the log changes size (the
  // progress panel below it comes and goes), unless the reader has
  // scrolled up.
  const pinned = useRef(true);
  useEffect(() => {
    const log = logRef.current;
    if (!log) return;
    const toEnd = () => {
      if (pinned.current) log.scrollTop = log.scrollHeight;
    };
    toEnd();
    const observer = new ResizeObserver(toEnd);
    observer.observe(log);
    if (log.firstElementChild) observer.observe(log.firstElementChild);
    return () => observer.disconnect();
  }, [messages.length]);
  const onLogScroll = () => {
    const log = logRef.current;
    if (log) pinned.current = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  };

  const active = state === "starting" || state === "running";
  const last = messages.at(-1);
  // A customer message without a reply yet: the assistant is on it.
  const waitingFor = active && last?.author === "customer" ? last : null;
  const now = useClock(waitingFor !== null || state === "starting");

  // The steps seen for this request, for the progress trail.
  const request = waitingFor?.id ?? "";
  if (activity && request !== "" && !(seen.request === request && seen.kinds.has(activity.kind))) {
    const kinds = seen.request === request ? new Set(seen.kinds) : new Set<ActivityKind>();
    kinds.add(activity.kind);
    setSeen({ request, kinds });
  }

  const send = (event?: FormEvent) => {
    event?.preventDefault();
    const content = draft.trim();
    if (!content || pending || !active) return;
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
  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      send();
    }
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
  const dot =
    state === "running"
      ? "bg-success"
      : state === "starting"
        ? "animate-signal bg-harbour"
        : state === "failed"
          ? "bg-danger"
          : "bg-slate";
  const latest = checkpoints.at(-1);
  const label = (c: Checkpoint) =>
    c.kind === "undo" ? fill(text.historyUndone, { summary: c.summary }) : c.summary;
  const author = (m: Message) =>
    m.author === "customer"
      ? text.chatYou
      : m.author === "agent"
        ? text.chatAgent
        : text.chatSystem;
  const startedMs = Date.parse(createdAt);

  return (
    <div className="grid min-h-0 flex-1 gap-4 lg:grid-cols-[minmax(22rem,26rem)_1fr]">
      {/* Chat */}
      <section
        aria-labelledby="chat-title"
        className="flex min-h-0 flex-col overflow-hidden rounded-2xl border border-line bg-paper"
      >
        <div className="border-b border-line px-5 py-3.5">
          <h2 id="chat-title" className="text-base font-semibold">
            {text.chatTitle}
          </h2>
          <p className="text-xs text-slate">{text.chatAgentHelp}</p>
        </div>
        {/* The log wraps the list: a role on the list itself would take
            its list semantics away from the items (axe: listitem). */}
        <div
          ref={logRef}
          role="log"
          aria-live="polite"
          aria-labelledby="chat-title"
          tabIndex={0}
          onScroll={onLogScroll}
          className="max-h-[60vh] min-h-48 flex-1 overflow-y-auto px-4 py-4 lg:max-h-none"
        >
          <ol className="flex flex-col gap-3">
            {messages.length === 0 ? (
              <li className="px-1 py-6 text-center text-sm text-slate">{text.chatEmpty}</li>
            ) : (
              messages.map((m) =>
                m.author === "system" ? (
                  <li key={m.id} className="px-2 text-center text-xs text-slate">
                    <span className="font-medium">
                      {author(m)}
                      <span className="sr-only">:</span>
                    </span>{" "}
                    <span className="whitespace-pre-wrap">{m.content}</span>
                  </li>
                ) : (
                  <li
                    key={m.id}
                    className={`flex flex-col gap-1 ${m.author === "customer" ? "items-end" : "items-start"}`}
                  >
                    <span className="px-1 text-xs font-medium text-slate">
                      {author(m)}
                      <span className="sr-only">:</span>
                    </span>{" "}
                    <span
                      className={`max-w-[92%] whitespace-pre-wrap break-words rounded-2xl px-3.5 py-2.5 text-sm ${
                        m.author === "customer"
                          ? "rounded-br-md bg-harbour text-white"
                          : "rounded-bl-md border border-line bg-fjord text-ink"
                      }`}
                    >
                      {m.content}
                    </span>
                  </li>
                ),
              )
            )}
          </ol>
        </div>
        <div className="flex flex-col gap-3 border-t border-line p-4">
          {waitingFor && (
            <Working
              text={text}
              since={waitingFor.created_at}
              activity={activity}
              seen={seen.request === request ? seen.kinds : new Set()}
              now={now}
            />
          )}
          {notice && (
            <p role="alert" className="rounded-lg bg-danger-tint px-3 py-2 text-sm text-danger">
              {notice}
            </p>
          )}
          <form
            onSubmit={send}
            className="flex flex-col gap-2 rounded-xl border border-line bg-paper p-2 focus-within:border-harbour"
          >
            <label htmlFor="chat-message" className="sr-only">
              {text.chatLabel}
            </label>
            <textarea
              id="chat-message"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={onKey}
              maxLength={16000}
              rows={3}
              disabled={!active}
              placeholder={text.chatPlaceholder}
              aria-describedby="chat-hint"
              className="resize-none rounded-lg px-2 py-1.5 text-sm text-ink placeholder:text-slate/80 focus-visible:outline-none disabled:bg-transparent"
            />
            <div className="flex items-center gap-3 px-1">
              <span id="chat-hint" className="flex-1 text-xs text-slate">
                {draft.length >= COUNT_FROM
                  ? fill(text.chatCount, { count: draft.length.toLocaleString() })
                  : text.chatHint}
              </span>
              <button
                type="submit"
                className={primary}
                disabled={pending || !active || draft.trim() === ""}
              >
                {pending ? text.chatSending : text.chatSend}
              </button>
            </div>
          </form>
        </div>
      </section>

      {/* Preview and changes */}
      <div className="flex min-h-0 flex-col gap-4">
        <section
          aria-labelledby="preview-title"
          className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border border-line bg-paper"
        >
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line px-5 py-3">
            <h2 id="preview-title" className="sr-only">
              {text.previewTitle}
            </h2>
            <div
              role="status"
              aria-live="polite"
              aria-label={text.builderStatus}
              className="flex min-w-0 flex-1 items-start gap-2.5"
            >
              <span aria-hidden="true" className={`mt-1.5 size-2.5 shrink-0 rounded-full ${dot}`} />
              <p className="min-w-0 text-sm">
                <span className="font-medium text-ink">{status}</span>
                {latest && (
                  <span className="block truncate text-xs text-slate">
                    {fill(text.builderLatest, { summary: label(latest) })}
                  </span>
                )}
                {undoing && <span className="block text-xs text-slate">{text.historyUndoing}</span>}
              </p>
            </div>
            <div className="flex gap-2">
              {frame && (
                <button
                  type="button"
                  className={`${secondary} px-3 py-1.5`}
                  aria-label={text.previewReload}
                  onClick={() => void enter()}
                >
                  <svg viewBox="0 0 16 16" aria-hidden="true" className="size-4">
                    <path
                      d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v2.8h-2.8"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.6"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                  {text.previewReloadShort}
                </button>
              )}
              {active && (
                <button
                  type="button"
                  className={`${secondary} px-3 py-1.5`}
                  aria-label={text.previewStop}
                  onClick={stop}
                  disabled={pending}
                >
                  <svg viewBox="0 0 16 16" aria-hidden="true" className="size-4">
                    <rect x="4" y="4" width="8" height="8" rx="1.5" fill="currentColor" />
                  </svg>
                  {text.previewStopShort}
                </button>
              )}
            </div>
          </div>
          {frame ? (
            <iframe
              key={frame}
              src={frame}
              title={text.previewFrame}
              sandbox="allow-scripts allow-same-origin allow-forms"
              referrerPolicy="no-referrer"
              className="h-[70vh] w-full flex-1 bg-white lg:h-auto"
            />
          ) : (
            <div className="grid min-h-72 flex-1 place-items-center bg-fjord/60 p-8">
              <div className="flex max-w-sm flex-col items-center gap-4 text-center">
                {state === "starting" && (
                  <span
                    aria-hidden="true"
                    className="relative h-1 w-40 overflow-hidden rounded-full bg-harbour-tint"
                  >
                    <span className="absolute inset-y-0 left-0 w-1/3 animate-signal rounded-full bg-harbour" />
                  </span>
                )}
                <p className="text-sm text-slate">{text.previewWaiting}</p>
                {state === "starting" && now > 0 && Number.isFinite(startedMs) && (
                  <p className="text-xs tabular-nums text-slate">
                    {fill(text.startingElapsed, { time: elapsed(now - startedMs) })}
                  </p>
                )}
              </div>
            </div>
          )}
        </section>

        <section
          aria-labelledby="history-title"
          className="flex max-h-72 flex-col overflow-hidden rounded-2xl border border-line bg-paper lg:max-h-64"
        >
          <div className="border-b border-line px-5 py-3">
            <h2 id="history-title" className="text-base font-semibold">
              {text.historyTitle}
            </h2>
            <p className="text-xs text-slate">{text.historyUndoNote}</p>
          </div>
          {checkpoints.length === 0 ? (
            <p className="px-5 py-4 text-sm text-slate">{text.historyEmpty}</p>
          ) : (
            <ol aria-labelledby="history-title" className="divide-y divide-line overflow-y-auto">
              {[...checkpoints].reverse().map((c) => (
                <li key={c.id} className="flex items-center gap-3 px-5 py-2.5">
                  <span
                    aria-hidden="true"
                    className={`grid size-6 shrink-0 place-items-center rounded-full ${c.kind === "undo" ? "bg-mist text-slate" : "bg-harbour-tint text-harbour-deep"}`}
                  >
                    <svg viewBox="0 0 16 16" className="size-3.5">
                      {c.kind === "undo" ? (
                        <path
                          d="M6 4L3 7l3 3M3.5 7H10a3 3 0 0 1 0 6H8"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="1.7"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                        />
                      ) : (
                        <path
                          d="M3.5 8.5l3 3 6-7"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="1.9"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                        />
                      )}
                    </svg>
                  </span>
                  <span className="min-w-0 flex-1 text-sm text-ink">{label(c)}</span>
                  {c.kind === "change" && active && (
                    <button
                      type="button"
                      className={`${secondary} px-3 py-1 text-xs`}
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
