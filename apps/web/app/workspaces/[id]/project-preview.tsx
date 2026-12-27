"use client";
// Start, watch, open and stop a project's preview (M1.6). The sandbox
// starts in the background; this component asks for its state every few
// seconds, which also keeps it from stopping as idle. The preview opens on
// its own address in a new tab without a link back to this page, and the
// link is fetched only when it is clicked (it works for five minutes).
import Link from "next/link";
import { useCallback, useEffect, useState, useTransition } from "react";

import { previewLink, previewState, startPreview, stopPreview } from "../../actions";
import { primary, secondary } from "../../ui";

export type PreviewText = Record<
  | "previewStart"
  | "previewStarting"
  | "previewRunning"
  | "previewOpen"
  | "previewStop"
  | "previewStopped"
  | "previewFailed"
  | "previewIdle"
  | "builderOpen",
  string
>;

type State = "none" | "starting" | "running" | "paused" | "stopped" | "failed";
const POLL_MS = 5000;

export function ProjectPreview({
  workspace,
  project,
  name,
  text,
}: {
  workspace: string;
  project: string;
  name: string;
  text: PreviewText;
}) {
  const storageKey = `preview:${workspace}:${project}`;
  const [session, setSession] = useState<string | null>(null);
  const [state, setState] = useState<State>("none");
  const [message, setMessage] = useState<string | null>(null);
  const [pending, start] = useTransition();

  // A session started earlier in this tab survives a reload.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      const saved = window.sessionStorage.getItem(storageKey);
      if (saved) {
        setSession(saved);
        setState("starting");
      }
    }, 0);
    return () => window.clearTimeout(timer);
  }, [storageKey]);

  const refresh = useCallback(async () => {
    if (!session) return;
    const result = await previewState(workspace, session);
    if (result.ok) {
      setState(result.state);
      if (result.state === "stopped" || result.state === "failed") {
        window.sessionStorage.removeItem(storageKey);
      }
    } else {
      setMessage(result.message);
    }
  }, [session, storageKey, workspace]);

  useEffect(() => {
    if (!session || state === "stopped" || state === "failed") return;
    const first = window.setTimeout(() => void refresh(), 0);
    const timer = window.setInterval(() => void refresh(), POLL_MS);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(timer);
    };
  }, [refresh, session, state]);

  const begin = () =>
    start(async () => {
      setMessage(null);
      const result = await startPreview(workspace, project);
      if (result.ok) {
        window.sessionStorage.setItem(storageKey, result.session);
        setSession(result.session);
        setState(result.state);
      } else {
        setMessage(result.message);
      }
    });
  const open = () =>
    start(async () => {
      setMessage(null);
      if (!session) return;
      const result = await previewLink(workspace, session);
      if (result.ok) window.open(result.url, "_blank", "noopener,noreferrer");
      else setMessage(result.message);
    });
  const stop = () =>
    start(async () => {
      if (!session) return;
      const result = await stopPreview(workspace, session);
      if (!result.ok && result.message) setMessage(result.message);
      else setState("stopped");
      window.sessionStorage.removeItem(storageKey);
    });

  const active = state === "starting" || state === "running";
  const status =
    state === "starting"
      ? text.previewStarting
      : state === "running"
        ? text.previewRunning
        : state === "stopped"
          ? text.previewStopped
          : state === "failed"
            ? text.previewFailed
            : null;

  const dot =
    state === "running"
      ? "bg-success"
      : state === "starting"
        ? "bg-signal animate-signal"
        : state === "failed"
          ? "bg-danger"
          : "bg-line";

  return (
    <div
      className="flex flex-col gap-2.5"
      aria-label={`${text.previewStart}: ${name}`}
      role="group"
    >
      <div className="flex flex-wrap gap-2">
        {!active && (
          <button type="button" className={secondary} onClick={begin} disabled={pending}>
            {text.previewStart}
          </button>
        )}
        {active && session && (
          <Link href={`/workspaces/${workspace}/sessions/${session}`} className={primary}>
            {text.builderOpen}
          </Link>
        )}
        {state === "running" && (
          <button type="button" className={secondary} onClick={open} disabled={pending}>
            {text.previewOpen}
          </button>
        )}
        {active && (
          <button type="button" className={secondary} onClick={stop} disabled={pending}>
            {text.previewStop}
          </button>
        )}
      </div>
      <p role="status" aria-live="polite" className="flex items-start gap-2 text-sm text-ink">
        {status && (
          <span aria-hidden="true" className={`mt-1.5 size-2 shrink-0 rounded-full ${dot}`} />
        )}
        <span>
          {status}
          {active && <span className="block text-slate">{text.previewIdle}</span>}
        </span>
      </p>
      {message && (
        <p role="alert" className="rounded-lg bg-danger-tint px-3 py-2 text-sm text-danger">
          {message}
        </p>
      )}
    </div>
  );
}
