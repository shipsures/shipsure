"use client";
// Reads the invitation token from the fragment, keeps it in this tab's
// session storage across a sign-in (the sign-in redirects drop the
// fragment), removes it from the address bar, and accepts on request.
import { useRouter } from "next/navigation";
import { useState, useSyncExternalStore, useTransition } from "react";

import { acceptInvitation } from "../actions";

const KEY = "shipsure.invitation";

/** Move a token from the fragment into session storage, then read it. */
function readToken(): string | null {
  const fromLink = window.location.hash.slice(1);
  if (fromLink) {
    sessionStorage.setItem(KEY, fromLink);
    window.history.replaceState(null, "", window.location.pathname);
  }
  return sessionStorage.getItem(KEY);
}

const noSubscription = () => () => {};

type Text = {
  accept: string;
  accepting: string;
  missing: string;
  signIn: string;
  signInToAccept: string;
};

export function AcceptInvitation({ text }: { text: Text }) {
  const router = useRouter();
  // `undefined` while rendering on the server: nothing to show yet.
  const token = useSyncExternalStore(noSubscription, readToken, () => undefined);
  const [message, setMessage] = useState<string | null>(null);
  const [signedOut, setSignedOut] = useState(false);
  const [pending, startTransition] = useTransition();

  const [joining, setJoining] = useState(false);

  if (token === undefined) return null;
  if (message) return <p role="alert">{message}</p>;
  if (joining) return <p role="status">{text.accepting}</p>;
  if (!token) return <p role="alert">{text.missing}</p>;

  const accept = () =>
    startTransition(async () => {
      const result = await acceptInvitation(token);
      if (result.kind === "joined") {
        setJoining(true);
        sessionStorage.removeItem(KEY);
        router.push(`/workspaces/${result.workspace}`);
      } else if (result.kind === "signed-out") {
        setSignedOut(true);
      } else {
        sessionStorage.removeItem(KEY);
        setMessage(result.message);
      }
    });

  return (
    <div className="flex flex-col gap-3">
      {signedOut ? (
        <>
          <p>{text.signInToAccept}</p>
          <a
            href="/v1/auth/login?return_to=%2Finvite"
            className="w-fit rounded bg-neutral-900 px-4 py-2 text-white focus-visible:outline-2 focus-visible:outline-offset-2"
          >
            {text.signIn}
          </a>
        </>
      ) : (
        <button
          type="button"
          onClick={accept}
          disabled={pending}
          className="w-fit rounded bg-neutral-900 px-4 py-2 text-white focus-visible:outline-2 focus-visible:outline-offset-2 disabled:opacity-60"
        >
          {pending ? text.accepting : text.accept}
        </button>
      )}
    </div>
  );
}
