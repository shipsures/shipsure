// The model proxy's session routes (decision 0045 §4), for the runner:
// the chat, the agent's replies, checkpoints and git tokens. Every call
// carries the session's credential. A 401 means the session has ended.

export class SessionEnded extends Error {
  override name = "SessionEnded";
}

export class ProxyUnavailable extends Error {
  override name = "ProxyUnavailable";
}

export interface ChatMessage {
  readonly id: string;
  readonly author: "customer" | "agent";
  readonly content: string;
  readonly created_at: string;
}

export interface GitToken {
  readonly token: string;
  readonly use_for_seconds: number;
}

export type Fetch = typeof fetch;

/** What the agent is doing, as the builder shows it (decision 0052). */
export const ACTIVITY_KINDS = ["thinking", "reading", "changing", "checking", "saving"] as const;
export type ActivityKind = (typeof ACTIVITY_KINDS)[number];

/** Repeat an unchanged activity at most this often (it shows the agent is
 * still alive). */
export const ACTIVITY_REPEAT_MS = 20_000;

/**
 * Sends activity in order without ever holding up or failing the agent:
 * a lost update only makes the builder's progress line less precise.
 */
export class ActivityReporter {
  readonly #send: (kind: ActivityKind) => Promise<void>;
  readonly #now: () => number;
  #last: { kind: ActivityKind; at: number } | null = null;
  #chain: Promise<void> = Promise.resolve();

  constructor(send: (kind: ActivityKind) => Promise<void>, now: () => number = Date.now) {
    this.#send = send;
    this.#now = now;
  }

  report(kind: ActivityKind): void {
    const at = this.#now();
    if (this.#last?.kind === kind && at - this.#last.at < ACTIVITY_REPEAT_MS) return;
    this.#last = { kind, at };
    this.#chain = this.#chain.then(() => this.#send(kind)).catch(() => undefined);
  }

  /** A new request starts from nothing. */
  reset(): void {
    this.#last = null;
  }

  /** Wait for the updates already sent (tests). */
  async flushed(): Promise<void> {
    await this.#chain;
  }
}

export class SessionClient {
  readonly #base: string;
  readonly #credential: string;
  readonly #fetch: Fetch;
  readonly #now: () => number;
  #token: { value: GitToken; until: number } | null = null;

  constructor(
    base: string,
    credential: string,
    fetchFn: Fetch = fetch,
    now: () => number = Date.now,
  ) {
    this.#base = base.replace(/\/+$/, "");
    this.#credential = credential;
    this.#fetch = fetchFn;
    this.#now = now;
  }

  async #call(method: "GET" | "POST", path: string, body?: unknown): Promise<Response> {
    const init: RequestInit = {
      method,
      headers: {
        authorization: `Bearer ${this.#credential}`,
        ...(body === undefined ? {} : { "content-type": "application/json" }),
      },
      signal: AbortSignal.timeout(30_000),
    };
    if (body !== undefined) init.body = JSON.stringify(body);
    let res: Response;
    try {
      res = await this.#fetch(`${this.#base}${path}`, init);
    } catch {
      throw new ProxyUnavailable(`${method} ${path}: unreachable`);
    }
    if (res.status === 401) throw new SessionEnded("the session has ended");
    if (!res.ok) throw new ProxyUnavailable(`${method} ${path}: ${String(res.status)}`);
    return res;
  }

  /** Messages after `after`, oldest first. */
  async messages(after?: string): Promise<ChatMessage[]> {
    const q = after === undefined ? "" : `?after=${encodeURIComponent(after)}`;
    const res = await this.#call("GET", `/v1/session/messages${q}`);
    return (await res.json()) as ChatMessage[];
  }

  /** Post the agent's reply; `clientKey` makes a retry safe. */
  async reply(content: string, clientKey: string): Promise<ChatMessage> {
    const res = await this.#call("POST", "/v1/session/messages", {
      content,
      client_key: clientKey,
    });
    return (await res.json()) as ChatMessage;
  }

  /** Report a pushed commit with its two summaries. */
  async checkpoint(commit: string, summary: string, technicalSummary: string): Promise<void> {
    await this.#call("POST", "/v1/session/checkpoints", {
      commit,
      summary,
      technical_summary: technicalSummary,
    });
  }

  /** Tell the builder what the agent is doing now (decision 0052). */
  async activity(kind: ActivityKind): Promise<void> {
    await this.#call("POST", "/v1/session/activity", { kind });
  }

  /** A GitHub token for this session's repository, reused until the
   * worker's `use_for_seconds` runs out (GitHub limits how many tokens an
   * installation may create). */
  async gitToken(): Promise<GitToken> {
    if (this.#token !== null && this.#now() < this.#token.until) return this.#token.value;
    const res = await this.#call("POST", "/v1/session/git-token");
    const value = (await res.json()) as GitToken;
    this.#token = { value, until: this.#now() + Math.max(0, value.use_for_seconds - 60) * 1000 };
    return value;
  }
}

/** Whether a model-call answer is the proxy's budget refusal (0045 §6). */
export function budgetLimit(status: number, body: string): string | null {
  if (status !== 429) return null;
  try {
    const p = JSON.parse(body) as { type?: unknown; limit?: unknown };
    if (p.type === "urn:shipsure:problem:model-budget-exhausted") {
      return typeof p.limit === "string" ? p.limit : "unknown";
    }
  } catch {
    return null;
  }
  return null;
}
