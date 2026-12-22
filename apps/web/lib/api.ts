// Server-side calls to the platform API. Runs only on the server: it passes
// on the browser's session cookie and nothing else. The browser never sees
// a token (decision 0027).
import "server-only";
import { z } from "zod";

export const SESSION_COOKIE = "__Host-shipsure_session";
const TIMEOUT_MS = 3000;

const Me = z.object({ subject: z.string().min(1).max(256) });
export type Me = z.infer<typeof Me>;

export type MeResult =
  { kind: "signed-in"; me: Me } | { kind: "signed-out" } | { kind: "unavailable" };

/** Who the session belongs to, asked of the API with the session cookie. */
export async function fetchMe(
  apiBase: string,
  sessionId: string | undefined,
  fetchImpl: typeof fetch = fetch,
): Promise<MeResult> {
  if (!sessionId) return { kind: "signed-out" };
  try {
    const response = await fetchImpl(`${apiBase}/v1/me`, {
      headers: { cookie: `${SESSION_COOKIE}=${sessionId}`, accept: "application/json" },
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    if (response.status === 401) return { kind: "signed-out" };
    if (!response.ok) return { kind: "unavailable" };
    const parsed = Me.safeParse(await response.json());
    return parsed.success ? { kind: "signed-in", me: parsed.data } : { kind: "unavailable" };
  } catch {
    return { kind: "unavailable" };
  }
}

// --- Workspaces, members, invitations and admin (M1.2) ----------------------

const Id = z.string().min(1).max(64);
const RoleName = z.enum(["owner", "editor", "viewer"]);
export type RoleName = z.infer<typeof RoleName>;

export const Workspace = z.object({ id: Id, name: z.string().min(1).max(100), role: RoleName });
export type Workspace = z.infer<typeof Workspace>;
export const WorkspacePage = z.object({ items: z.array(Workspace), next: z.string().nullish() });
export const Member = z.object({ user_id: Id, email: z.string().max(320), role: RoleName });
export type Member = z.infer<typeof Member>;
export const MemberPage = z.object({ items: z.array(Member), next: z.string().nullish() });
export const CreatedInvitation = z.object({
  id: Id,
  token: z.string().min(16).max(128),
  expires_at: z.string().max(40),
});
export const TesterInvited = z.object({ status: z.enum(["invited", "already_exists"]) });

/**
 * What an API call came to. `refused` carries the status (400, 403, 404,
 * 409, 429) and, when the API names one, the problem type (RFC 9457), for
 * example `urn:shipsure:problem:sandbox-limit`.
 */
export type ApiResult<T> =
  | { kind: "ok"; status: number; data: T }
  | { kind: "signed-out" }
  | { kind: "refused"; status: number; problem?: string | undefined }
  | { kind: "unavailable" };

const ProblemType = z.object({ type: z.string().max(200) });

export type CallOptions<T> = {
  /** The browser's session id; without it the call is not made. */
  sessionId: string | undefined;
  method?: "GET" | "POST" | "PUT" | "DELETE" | undefined;
  body?: unknown;
  /**
   * The browser request's own `Origin` header, passed on for changes. The
   * API checks it against the platform's origin (CSRF), so the web app
   * never vouches for a request itself.
   */
  origin?: string | null | undefined;
  idempotencyKey?: string | undefined;
  schema?: z.ZodType<T> | undefined;
};

/** Call the API on the browser's behalf with only its session cookie. */
export async function callApi<T = null>(
  apiBase: string,
  path: string,
  options: CallOptions<T>,
  fetchImpl: typeof fetch = fetch,
): Promise<ApiResult<T>> {
  if (!options.sessionId) return { kind: "signed-out" };
  const headers: Record<string, string> = {
    cookie: `${SESSION_COOKIE}=${options.sessionId}`,
    accept: "application/json",
  };
  if (options.body !== undefined) headers["content-type"] = "application/json";
  if (options.origin) headers.origin = options.origin;
  if (options.idempotencyKey) headers["idempotency-key"] = options.idempotencyKey;
  try {
    const response = await fetchImpl(`${apiBase}${path}`, {
      method: options.method ?? "GET",
      headers,
      body: options.body === undefined ? null : JSON.stringify(options.body),
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    if (response.status === 401) return { kind: "signed-out" };
    if (response.status >= 500) return { kind: "unavailable" };
    if (!response.ok) {
      const problem = ProblemType.safeParse(await response.json().catch(() => null));
      return {
        kind: "refused",
        status: response.status,
        problem:
          problem.success && problem.data.type !== "about:blank" ? problem.data.type : undefined,
      };
    }
    if (!options.schema) return { kind: "ok", status: response.status, data: null as T };
    const parsed = options.schema.safeParse(await response.json());
    return parsed.success
      ? { kind: "ok", status: response.status, data: parsed.data }
      : { kind: "unavailable" };
  } catch {
    return { kind: "unavailable" };
  }
}

// --- Projects and the stack recommendation (M1.4) ---------------------------

const Text = z.object({ sv: z.string().max(500), en: z.string().max(500) });
const AnswerValue = z.enum(["yes", "no", "unsure"]);
export type AnswerValue = z.infer<typeof AnswerValue>;

export const RubricView = z.object({
  version: z.number().int().positive(),
  backend: z.object({ id: z.string().max(64), note: Text }),
  questions: z
    .array(
      z.object({
        id: z.string().max(64),
        ask_if: z.record(z.string(), AnswerValue).optional(),
        text: Text,
      }),
    )
    .max(3),
  options: z.record(
    z.string(),
    z.object({
      web_kind: z.enum(["static", "server"]),
      name: Text,
      detail: z.string().max(200),
      extra_monthly_cost_usd: z.number().int().nonnegative(),
    }),
  ),
});
export type RubricView = z.infer<typeof RubricView>;

export const RecommendationView = z.object({
  rubric_version: z.number().int(),
  recommended: z.string().max(64),
  alternative: z.string().max(64),
  reason: Text,
  monthly_cost_difference_usd: z.number().int(),
});
export type RecommendationView = z.infer<typeof RecommendationView>;

export const Project = z.object({
  id: Id,
  name: z.string().max(100),
  slug: z.string().max(40),
  web_kind: z.enum(["static", "server"]),
});
export type Project = z.infer<typeof Project>;
export const ProjectPage = z.object({ items: z.array(Project), next: z.string().nullish() });

// --- Builder sessions and previews (M1.6) -----------------------------------

export const Session = z.object({
  id: Id,
  project_id: Id,
  state: z.enum(["starting", "running", "paused", "stopped", "failed"]),
  stop_reason: z.string().max(40).nullish(),
  created_at: z.string().max(40),
});
export type Session = z.infer<typeof Session>;
export const PreviewLink = z.object({ url: z.string().url().max(1000) });

// --- The builder: chat, checkpoints and undo (M1.7) --------------------------

export const Message = z.object({
  id: Id,
  author: z.enum(["customer", "agent", "system"]),
  content: z.string().max(16000),
  created_at: z.string().max(40),
});
export type Message = z.infer<typeof Message>;
export const MessagePage = z.object({ items: z.array(Message) });

export const Checkpoint = z.object({
  id: Id,
  kind: z.enum(["change", "undo"]),
  summary: z.string().max(200),
  undoes: Id.nullish(),
  created_at: z.string().max(40),
});
export type Checkpoint = z.infer<typeof Checkpoint>;
export const CheckpointPage = z.object({ items: z.array(Checkpoint) });
