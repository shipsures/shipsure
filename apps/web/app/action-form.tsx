"use client";
// A form bound to a server action that answers with a message (and for
// invitations, a link to pass on). Fields come from the server-rendered
// page; this component only shows the action's answer.
import { type ReactNode, useActionState } from "react";

import type { FormState } from "./actions";
import { field, label, primary } from "./ui";

type Props = {
  action: (state: FormState, form: FormData) => Promise<FormState>;
  submitLabel: string;
  linkLabel?: string;
  children: ReactNode;
  className?: string;
};

export function ActionForm({ action, submitLabel, linkLabel, children, className }: Props) {
  const [state, formAction, pending] = useActionState(action, null);
  return (
    <form action={formAction} className={className ?? "flex flex-col gap-3"}>
      {children}
      <button type="submit" className={`w-fit ${primary}`} disabled={pending}>
        {submitLabel}
      </button>
      {state && (
        <p
          role={state.ok ? "status" : "alert"}
          className={`rounded-lg px-3 py-2 text-sm ${state.ok ? "bg-harbour-tint text-harbour-deep" : "bg-danger-tint text-danger"}`}
        >
          {state.message}
        </p>
      )}
      {state?.link && (
        <label className="flex flex-col gap-1.5">
          <span className={label}>{linkLabel}</span>
          <input
            readOnly
            value={state.link}
            className={`${field} text-sm`}
            onFocus={(e) => e.currentTarget.select()}
          />
        </label>
      )}
    </form>
  );
}
