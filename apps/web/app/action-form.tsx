"use client";
// A form bound to a server action that answers with a message (and for
// invitations, a link to pass on). Fields come from the server-rendered
// page; this component only shows the action's answer.
import { type ReactNode, useActionState } from "react";

import type { FormState } from "./actions";

type Props = {
  action: (state: FormState, form: FormData) => Promise<FormState>;
  submitLabel: string;
  linkLabel?: string;
  children: ReactNode;
  className?: string;
};

export const button =
  "rounded bg-neutral-900 px-4 py-2 text-white focus-visible:outline-2 focus-visible:outline-offset-2 disabled:opacity-60";
export const input =
  "rounded border border-neutral-400 px-3 py-2 focus-visible:outline-2 focus-visible:outline-offset-2";

export function ActionForm({ action, submitLabel, linkLabel, children, className }: Props) {
  const [state, formAction, pending] = useActionState(action, null);
  return (
    <form action={formAction} className={className ?? "flex flex-col gap-3"}>
      {children}
      <button type="submit" className={`w-fit ${button}`} disabled={pending}>
        {submitLabel}
      </button>
      {state && (
        <p role={state.ok ? "status" : "alert"} className={state.ok ? "" : "text-red-800"}>
          {state.message}
        </p>
      )}
      {state?.link && (
        <label className="flex flex-col gap-1">
          <span>{linkLabel}</span>
          <input
            readOnly
            value={state.link}
            className={`${input} font-mono text-sm`}
            onFocus={(e) => e.currentTarget.select()}
          />
        </label>
      )}
    </form>
  );
}
