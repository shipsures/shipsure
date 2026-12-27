// The agent's progress as the builder shows it (decision 0052): five fixed
// kinds from the event stream, and how long the customer has waited.

export const ACTIVITY_KINDS = ["thinking", "reading", "changing", "checking", "saving"] as const;
export type ActivityKind = (typeof ACTIVITY_KINDS)[number];

export type Activity = { kind: ActivityKind; since: string };

/** Without a sign from the agent for this long, say it is still working. */
export const STALE_AFTER_MS = 3 * 60_000;

/** An `activity` event that names a kind (`{kind: null}` means idle). */
export function isActivity(v: unknown): v is Activity {
  const a = v as { kind?: unknown; since?: unknown } | null;
  return (
    typeof a?.kind === "string" &&
    (ACTIVITY_KINDS as readonly string[]).includes(a.kind) &&
    typeof a.since === "string" &&
    a.since.length <= 40
  );
}

/** A duration as people read it: "45 s", "3 min 05 s". */
export function elapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return minutes === 0
    ? `${String(seconds)} s`
    : `${String(minutes)} min ${String(seconds).padStart(2, "0")} s`;
}
