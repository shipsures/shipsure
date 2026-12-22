"use server";
// Server actions for workspaces, members, invitations and the admin page.
// Every action is a public endpoint: it authorises nothing itself but
// passes the browser's session cookie and Origin header to the API, which
// checks the session, the origin (CSRF) and the caller's role on every call
// (AGENTS.md §6 Web). Next.js also refuses actions from another origin.
import { revalidatePath } from "next/cache";
import { redirect } from "next/navigation";

import {
  type AnswerValue,
  CreatedInvitation,
  Message,
  PreviewLink,
  Project,
  RecommendationView,
  type RoleName,
  Session,
  TesterInvited,
  Workspace,
  callApi,
} from "@/lib/api";
import { type MessageKey, t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

export type FormState = { ok: boolean; message: string; link?: string } | null;

const ROLES: readonly RoleName[] = ["owner", "editor", "viewer"];
const ID = /^[a-z]{2,3}_[0-9a-z]{26}$/;

function field(form: FormData, name: string): string {
  const value = form.get(name);
  return typeof value === "string" ? value.trim() : "";
}

function role(form: FormData): RoleName | null {
  const value = field(form, "role");
  return (ROLES as readonly string[]).includes(value) ? (value as RoleName) : null;
}

/** The message for a refusal the user can do something about. */
function refusal(status: number, byStatus: Partial<Record<number, MessageKey>>): MessageKey {
  if (status === 429) return "tooMany";
  return byStatus[status] ?? "notAllowed";
}

export async function createWorkspace(_: FormState, form: FormData): Promise<FormState> {
  const ctx = await requestContext();
  const name = field(form, "name");
  const key = field(form, "key");
  const result = await callApi(ctx.apiBase, "/v1/workspaces", {
    sessionId: ctx.sessionId,
    method: "POST",
    body: { name },
    origin: ctx.origin,
    idempotencyKey: key.length > 0 && key.length <= 128 ? key : undefined,
    schema: Workspace,
  });
  if (result.kind === "ok") redirect(`/workspaces/${result.data.id}`);
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return {
    ok: false,
    message: t(
      ctx.locale,
      refusal(result.status, { 400: "invalidName", 403: "noAccess", 409: "workspaceLimit" }),
    ),
  };
}

export async function invite(_: FormState, form: FormData): Promise<FormState> {
  const ctx = await requestContext();
  const workspace = field(form, "workspace");
  const email = field(form, "email");
  const chosen = role(form);
  if (!ID.test(workspace) || !chosen) return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(ctx.apiBase, `/v1/workspaces/${workspace}/invitations`, {
    sessionId: ctx.sessionId,
    method: "POST",
    body: { email, role: chosen },
    origin: ctx.origin,
    schema: CreatedInvitation,
  });
  if (result.kind === "ok") {
    // The token travels in the fragment, which browsers never send to a
    // server, so it stays out of every access log.
    return {
      ok: true,
      message: t(ctx.locale, "inviteLink", { email }),
      link: `${ctx.origin ?? ""}/invite#${result.data.token}`,
    };
  }
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: t(ctx.locale, refusal(result.status, { 400: "invalidEmail" })) };
}

export async function changeMember(_: FormState, form: FormData): Promise<FormState> {
  const ctx = await requestContext();
  const workspace = field(form, "workspace");
  const member = field(form, "member");
  const remove = field(form, "intent") === "remove";
  const chosen = role(form);
  if (!ID.test(workspace) || !ID.test(member) || (!remove && !chosen)) {
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  }
  const result = await callApi(ctx.apiBase, `/v1/workspaces/${workspace}/members/${member}`, {
    sessionId: ctx.sessionId,
    method: remove ? "DELETE" : "PUT",
    body: remove ? undefined : { role: chosen },
    origin: ctx.origin,
  });
  if (result.kind === "ok") {
    revalidatePath(`/workspaces/${workspace}`);
    return { ok: true, message: t(ctx.locale, "saved") };
  }
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: t(ctx.locale, refusal(result.status, { 409: "lastOwner" })) };
}

export type AcceptResult =
  | { kind: "joined"; workspace: string }
  | { kind: "signed-out" }
  | { kind: "failed"; message: string };

export async function acceptInvitation(token: string): Promise<AcceptResult> {
  const ctx = await requestContext();
  if (!/^[A-Za-z0-9_-]{16,128}$/.test(token)) {
    return { kind: "failed", message: t(ctx.locale, "invitationInvalid") };
  }
  const result = await callApi(ctx.apiBase, "/v1/invitations/accept", {
    sessionId: ctx.sessionId,
    method: "POST",
    body: { token },
    origin: ctx.origin,
    schema: Workspace,
  });
  if (result.kind === "ok") return { kind: "joined", workspace: result.data.id };
  if (result.kind === "signed-out") return { kind: "signed-out" };
  if (result.kind === "unavailable")
    return { kind: "failed", message: t(ctx.locale, "unavailable") };
  return {
    kind: "failed",
    message: t(
      ctx.locale,
      refusal(result.status, { 403: "invitationWrongAccount", 404: "invitationInvalid" }),
    ),
  };
}

export async function inviteTester(_: FormState, form: FormData): Promise<FormState> {
  const ctx = await requestContext();
  const email = field(form, "email");
  const result = await callApi(ctx.apiBase, "/v1/admin/testers", {
    sessionId: ctx.sessionId,
    method: "POST",
    body: { email },
    origin: ctx.origin,
    schema: TesterInvited,
  });
  if (result.kind === "ok") {
    const key = result.data.status === "invited" ? "testerInvited" : "testerExists";
    return { ok: true, message: t(ctx.locale, key, { email }) };
  }
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return {
    ok: false,
    message: t(ctx.locale, refusal(result.status, { 400: "invalidEmail", 403: "adminRefused" })),
  };
}

const ANSWER_VALUES = new Set(["yes", "no", "unsure"]);

/** Only well-formed answers; the API checks them against the rubric. */
function cleanAnswers(answers: Record<string, string>): Record<string, AnswerValue> | null {
  const entries = Object.entries(answers);
  if (entries.length > 3) return null;
  for (const [k, v] of entries) {
    if (!/^[a-z_]{1,64}$/.test(k) || !ANSWER_VALUES.has(v)) return null;
  }
  return answers as Record<string, AnswerValue>;
}

export type RecommendResult =
  { kind: "ok"; recommendation: RecommendationView } | { kind: "failed"; message: string };

export async function recommendStack(answers: Record<string, string>): Promise<RecommendResult> {
  const ctx = await requestContext();
  const clean = cleanAnswers(answers);
  if (!clean) return { kind: "failed", message: t(ctx.locale, "answerAll") };
  const result = await callApi(ctx.apiBase, "/v1/stack/recommendation", {
    sessionId: ctx.sessionId,
    method: "POST",
    body: { answers: clean },
    origin: ctx.origin,
    schema: RecommendationView,
  });
  if (result.kind === "ok") return { kind: "ok", recommendation: result.data };
  if (result.kind === "signed-out") return { kind: "failed", message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable")
    return { kind: "failed", message: t(ctx.locale, "unavailable") };
  return { kind: "failed", message: t(ctx.locale, refusal(result.status, { 400: "answerAll" })) };
}

export async function createProject(
  workspace: string,
  name: string,
  answers: Record<string, string>,
  choice: "recommended" | "alternative",
): Promise<{ ok: false; message: string } | undefined> {
  const ctx = await requestContext();
  const clean = cleanAnswers(answers);
  if (!ID.test(workspace) || !clean || (choice !== "recommended" && choice !== "alternative")) {
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  }
  const result = await callApi(ctx.apiBase, `/v1/workspaces/${workspace}/projects`, {
    sessionId: ctx.sessionId,
    method: "POST",
    body: { name: name.trim(), answers: clean, choice },
    origin: ctx.origin,
    schema: Project,
  });
  if (result.kind === "ok") {
    revalidatePath(`/workspaces/${workspace}`);
    return undefined;
  }
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return {
    ok: false,
    message: t(ctx.locale, refusal(result.status, { 400: "invalidName", 409: "projectExists" })),
  };
}

// --- Builder sessions and previews (M1.6) -----------------------------------

export type PreviewState =
  { ok: true; session: string; state: Session["state"] } | { ok: false; message: string };

function sessionRefusal(locale: Parameters<typeof t>[0], status: number, problem?: string): string {
  if (problem === "urn:shipsure:problem:sandbox-limit") return t(locale, "previewLimit");
  if (problem === "urn:shipsure:problem:not-ready") return t(locale, "previewNotReady");
  return t(locale, refusal(status, {}));
}

/** Start a builder session (and its sandbox) on a project. */
export async function startPreview(workspace: string, project: string): Promise<PreviewState> {
  const ctx = await requestContext();
  if (!ID.test(workspace) || !ID.test(project))
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(
    ctx.apiBase,
    `/v1/workspaces/${workspace}/projects/${project}/sessions`,
    {
      sessionId: ctx.sessionId,
      method: "POST",
      origin: ctx.origin,
      schema: Session,
    },
  );
  if (result.kind === "ok") return { ok: true, session: result.data.id, state: result.data.state };
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: sessionRefusal(ctx.locale, result.status, result.problem) };
}

/** A session's state. Asking counts as activity (idle sandboxes stop). */
export async function previewState(workspace: string, session: string): Promise<PreviewState> {
  const ctx = await requestContext();
  if (!ID.test(workspace) || !ID.test(session))
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(ctx.apiBase, `/v1/workspaces/${workspace}/sessions/${session}`, {
    sessionId: ctx.sessionId,
    schema: Session,
  });
  if (result.kind === "ok") return { ok: true, session: result.data.id, state: result.data.state };
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: sessionRefusal(ctx.locale, result.status, result.problem) };
}

/** A five-minute link to the preview, for this user only. */
export async function previewLink(
  workspace: string,
  session: string,
): Promise<{ ok: true; url: string } | { ok: false; message: string }> {
  const ctx = await requestContext();
  if (!ID.test(workspace) || !ID.test(session))
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(
    ctx.apiBase,
    `/v1/workspaces/${workspace}/sessions/${session}/preview`,
    {
      sessionId: ctx.sessionId,
      method: "POST",
      origin: ctx.origin,
      schema: PreviewLink,
    },
  );
  if (result.kind === "ok") return { ok: true, url: result.data.url };
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: sessionRefusal(ctx.locale, result.status, result.problem) };
}

/** Stop a session's sandbox. */
export async function stopPreview(
  workspace: string,
  session: string,
): Promise<{ ok: boolean; message?: string }> {
  const ctx = await requestContext();
  if (!ID.test(workspace) || !ID.test(session))
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(
    ctx.apiBase,
    `/v1/workspaces/${workspace}/sessions/${session}/stop`,
    {
      sessionId: ctx.sessionId,
      method: "POST",
      origin: ctx.origin,
    },
  );
  if (result.kind === "ok") return { ok: true };
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: sessionRefusal(ctx.locale, result.status, result.problem) };
}

// --- The builder: chat and undo (M1.7) --------------------------------------

export type SendResult = { ok: true; message: Message } | { ok: false; message: string };

/**
 * Send a chat message. The API refuses key-like text before storing it
 * (TM-006); the browser never sees why beyond the plain message.
 */
export async function sendMessage(
  workspace: string,
  session: string,
  content: string,
  key: string,
): Promise<SendResult> {
  const ctx = await requestContext();
  if (!ID.test(workspace) || !ID.test(session) || typeof content !== "string")
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(
    ctx.apiBase,
    `/v1/workspaces/${workspace}/sessions/${session}/messages`,
    {
      sessionId: ctx.sessionId,
      method: "POST",
      body: { content: content.slice(0, 5000) },
      origin: ctx.origin,
      idempotencyKey:
        typeof key === "string" && key.length > 0 && key.length <= 128 ? key : undefined,
      schema: Message,
    },
  );
  if (result.kind === "ok") return { ok: true, message: result.data };
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  if (result.problem === "urn:shipsure:problem:secret-in-message")
    return { ok: false, message: t(ctx.locale, "chatSecret") };
  if (result.problem === "urn:shipsure:problem:message-too-long")
    return { ok: false, message: t(ctx.locale, "chatTooLong") };
  if (result.problem === "urn:shipsure:problem:not-ready")
    return { ok: false, message: t(ctx.locale, "chatEnded") };
  return { ok: false, message: t(ctx.locale, refusal(result.status, {})) };
}

/** Undo a checkpoint: the worker adds a commit restoring the earlier state. */
export async function undoCheckpoint(
  workspace: string,
  session: string,
  checkpoint: string,
): Promise<{ ok: boolean; message?: string }> {
  const ctx = await requestContext();
  if (!ID.test(workspace) || !ID.test(session) || !ID.test(checkpoint))
    return { ok: false, message: t(ctx.locale, "notAllowed") };
  const result = await callApi(
    ctx.apiBase,
    `/v1/workspaces/${workspace}/sessions/${session}/checkpoints/${checkpoint}/undo`,
    {
      sessionId: ctx.sessionId,
      method: "POST",
      origin: ctx.origin,
    },
  );
  if (result.kind === "ok") return { ok: true };
  if (result.kind === "signed-out") return { ok: false, message: t(ctx.locale, "signedOut") };
  if (result.kind === "unavailable") return { ok: false, message: t(ctx.locale, "unavailable") };
  return { ok: false, message: sessionRefusal(ctx.locale, result.status, result.problem) };
}
