// The builder for one session (M1.7, decision 0043): chat, the preview in a
// frame, the history of changes with undo, and a status strip. The API
// decides what the caller may see; this page only renders it.
import Link from "next/link";
import { notFound } from "next/navigation";

import { CheckpointPage, MessagePage, ProjectPage, Session, Workspace, callApi } from "@/lib/api";
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { Builder, type BuilderText } from "./builder";

export const dynamic = "force-dynamic";

const WORKSPACE_ID = /^ws_[0-7][0-9a-hjkmnp-tv-z]{25}$/;
const SESSION_ID = /^ses_[0-7][0-9a-hjkmnp-tv-z]{25}$/;

const TEXT_KEYS = [
  "builderStatus",
  "builderStarting",
  "builderRunning",
  "builderStopped",
  "builderFailed",
  "builderLatest",
  "chatTitle",
  "chatLabel",
  "chatSend",
  "chatEmpty",
  "chatYou",
  "chatAgent",
  "chatSystem",
  "chatAgentSoon",
  "previewTitle",
  "previewFrame",
  "previewReload",
  "previewWaiting",
  "previewStop",
  "historyTitle",
  "historyEmpty",
  "historyUndo",
  "historyUndoLabel",
  "historyUndone",
  "historyUndoing",
  "historyUndoNote",
] as const satisfies readonly (keyof BuilderText)[];

export default async function BuilderPage({
  params,
}: {
  params: Promise<{ id: string; sessionId: string }>;
}) {
  const { id, sessionId } = await params;
  if (!WORKSPACE_ID.test(id) || !SESSION_ID.test(sessionId)) notFound();
  const ctx = await requestContext();
  const { locale } = ctx;
  const base = `/v1/workspaces/${id}`;
  const [workspace, session, projects, messages, checkpoints] = await Promise.all([
    callApi(ctx.apiBase, base, { sessionId: ctx.sessionId, schema: Workspace }),
    callApi(ctx.apiBase, `${base}/sessions/${sessionId}`, {
      sessionId: ctx.sessionId,
      schema: Session,
    }),
    callApi(ctx.apiBase, `${base}/projects?limit=100`, {
      sessionId: ctx.sessionId,
      schema: ProjectPage,
    }),
    callApi(ctx.apiBase, `${base}/sessions/${sessionId}/messages`, {
      sessionId: ctx.sessionId,
      schema: MessagePage,
    }),
    callApi(ctx.apiBase, `${base}/sessions/${sessionId}/checkpoints`, {
      sessionId: ctx.sessionId,
      schema: CheckpointPage,
    }),
  ]);

  const back = (
    <Link href={`/workspaces/${id}`} className="w-fit underline">
      {t(locale, "builderBack")}
    </Link>
  );
  if (workspace.kind !== "ok" || session.kind !== "ok") {
    const failed = workspace.kind !== "ok" ? workspace : session;
    const key =
      failed.kind === "signed-out"
        ? "signedOut"
        : failed.kind === "unavailable"
          ? "unavailable"
          : "noWorkspaceAccess";
    return (
      <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
        <p role="alert">{t(locale, key)}</p>
        {back}
      </main>
    );
  }
  const project =
    projects.kind === "ok"
      ? projects.data.items.find((p) => p.id === session.data.project_id)
      : undefined;
  const text = Object.fromEntries(TEXT_KEYS.map((k) => [k, t(locale, k)])) as BuilderText;

  return (
    <main className="mx-auto flex max-w-6xl flex-col gap-4 p-6">
      {back}
      <h1 className="text-2xl font-semibold">
        {t(locale, "builderTitle", { name: project?.name ?? workspace.data.name })}
      </h1>
      <p className="rounded border border-amber-700 bg-amber-50 p-3 text-sm text-neutral-900">
        {t(locale, "builderPublicNotice")}
      </p>
      <Builder
        workspace={id}
        session={sessionId}
        initialState={session.data.state}
        initialMessages={messages.kind === "ok" ? messages.data.items : []}
        initialCheckpoints={checkpoints.kind === "ok" ? checkpoints.data.items : []}
        text={text}
      />
    </main>
  );
}
