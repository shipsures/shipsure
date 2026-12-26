// Loop detection (decision 0044 §3): the same tool call three times in a
// row, the same failing test three times, or 60 tool steps for one request
// (decision 0048; was 25) stop the agent, and the customer is told why.

export const MAX_STEPS = 60;
export const MAX_REPEATS = 3;

export type StopReason = "steps" | "repeated-call" | "repeated-failure";

export class LoopGuard {
  #steps = 0;
  #lastCall = "";
  #lastTool = "";
  #callRepeats = 0;
  #lastFailure = "";
  #failureRepeats = 0;
  #stopped: StopReason | null = null;

  /** Why the agent must stop, if it must. */
  get stopped(): StopReason | null {
    return this.#stopped;
  }

  /** The name of the last tool called, for the stop's log line. */
  get lastTool(): string {
    return this.#lastTool;
  }

  /** Count one tool call. */
  call(name: string, input: unknown): void {
    this.#steps += 1;
    this.#lastTool = name;
    const key = `${name}:${stableJson(input)}`;
    this.#callRepeats = key === this.#lastCall ? this.#callRepeats + 1 : 1;
    this.#lastCall = key;
    if (this.#callRepeats >= MAX_REPEATS) this.#stopped ??= "repeated-call";
    if (this.#steps >= MAX_STEPS) this.#stopped ??= "steps";
  }

  /** Count a failing test run, by a signature of its output. */
  failure(signature: string): void {
    this.#failureRepeats = signature === this.#lastFailure ? this.#failureRepeats + 1 : 1;
    this.#lastFailure = signature;
    if (this.#failureRepeats >= MAX_REPEATS) this.#stopped ??= "repeated-failure";
  }

  /** A passing run ends a series of failures. */
  passed(): void {
    this.#lastFailure = "";
    this.#failureRepeats = 0;
  }
}

/** JSON with sorted keys, so equal inputs give equal strings. */
export function stableJson(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(stableJson).join(",")}]`;
  if (value !== null && typeof value === "object") {
    const entries = Object.entries(value as Record<string, unknown>).sort(([a], [b]) =>
      a < b ? -1 : 1,
    );
    return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${stableJson(v)}`).join(",")}}`;
  }
  return value === undefined ? "null" : JSON.stringify(value);
}

/** A failure's signature: the lines that name failures, without numbers
 * that change between runs (times, line counts). */
export function failureSignature(output: string): string {
  const lines = output
    .split("\n")
    .filter((l) => /fail|error|panicked|assert/i.test(l))
    .map((l) =>
      l
        .replace(/\d+(\.\d+)?\s*(ms|s)\b/g, "")
        .replace(/\s+/g, " ")
        .trim(),
    );
  return lines.slice(0, 20).join("\n");
}
