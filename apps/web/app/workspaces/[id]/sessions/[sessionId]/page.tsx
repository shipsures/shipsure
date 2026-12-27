// The builder for one session (M1.7, decision 0043): chat, the preview in a
// frame, the history of changes with undo, and a status strip. The API
// decides what the caller may see; this page only renders it.
import Link from "next/link";
import { notFound } from "next/navigation";

import { CheckpointPage, MessagePage, ProjectPage, Session, Workspace, callApi } from "@/lib/api";
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { Shell } from "../../../../shell";
import { pad, page, panel } from "../../../../ui";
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
  "startingElapsed",
  "chatTitle",
  "chatLabel",
  "chatSend",
  "chatSending",
  "chatEmpty",
  "chatYou",
  "chatAgent",
  "chatSystem",
  "chatAgentHelp",
  "chatPlaceholder",
  "chatHint",
  "chatCount",
  "activityTitle",
  "activityWaiting",
  "activityThinking",
  "activityReading",
  "activityChanging",
  "activityChecking",
  "activitySaving",
  "activityStill",
  "activityElapsed",
  "stepThinking",
  "stepReading",
  "stepChanging",
  "stepChecking",
  "stepSaving",
  "previewTitle",
  "previewFrame",
  "previewReload",
  "previewReloadShort",
  "previewWaiting",
  "previewStop",
  "previewStopShort",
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

  const signedIn = Boolean(ctx.sessionId);
  const crumbs = [
    { href: "/", label: t(locale, "navHome") },
    ...(workspace.kind === "ok" ? [{ href: `/workspaces/${id}`, label: workspace.data.name }] : []),
  ];
  if (workspace.kind !== "ok" || session.kind !== "ok") {
    const failed = workspace.kind !== "ok" ? workspace : session;
    const key =
      failed.kind === "signed-out"
        ? "signedOut"
        : failed.kind === "unavailable"
          ? "unavailable"
          : "noWorkspaceAccess";
    return (
      <>
        <Shell locale={locale} signedIn={signedIn} crumbs={crumbs} />
        <main className={`${page} flex flex-col gap-4`}>
          <p role="alert" className={`${panel} ${pad}`}>
            {t(locale, key)}
          </p>
          <Link
            href={`/workspaces/${id}`}
            className="w-fit text-sm font-medium text-harbour underline"
          >
            {t(locale, "builderBack")}
          </Link>
        </main>
      </>
    );
  }
  const project =
    projects.kind === "ok"
      ? projects.data.items.find((p) => p.id === session.data.project_id)
      : undefined;
  const name = project?.name ?? workspace.data.name;
  const text = Object.fromEntries(TEXT_KEYS.map((k) => [k, t(locale, k)])) as BuilderText;
  const title = t(locale, "builderTitle", { name });
  const prefix = title.slice(0, Math.max(0, title.length - name.length)).trimEnd();

  return (
    <div className="flex min-h-screen flex-col lg:h-dvh">
      <Shell locale={locale} signedIn={signedIn} crumbs={[...crumbs, { label: name }]} wide />
      <main className="flex min-h-0 flex-1 flex-col gap-4 px-4 py-4 sm:px-6">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <h1 className="text-xl font-bold">
            {title.endsWith(name) ? (
              <>
                <span className="font-medium text-slate">{prefix}</span> {name}
              </>
            ) : (
              title
            )}
          </h1>
          <p className="flex items-center gap-2 rounded-full bg-mist px-3 py-1 text-xs text-ink">
            <svg viewBox="0 0 16 16" aria-hidden="true" className="size-3.5 shrink-0 text-slate">
              <circle cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" strokeWidth="1.4" />
              <path
                d="M8 7v4M8 4.6v.1"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
              />
            </svg>
            {t(locale, "builderPublicNotice")}
          </p>
        </div>
        <Builder
          workspace={id}
          session={sessionId}
          initialState={session.data.state}
          createdAt={session.data.created_at}
          initialMessages={messages.kind === "ok" ? messages.data.items : []}
          initialCheckpoints={checkpoints.kind === "ok" ? checkpoints.data.items : []}
          text={text}
        />
      </main>
    </div>
  );
}
