// Sign-up, email confirmation, sign-in, sign-out and password reset, using
// the backend's pre-built auth module (/api/auth). Every answer the user
// sees comes from the message files.
import { type FormEvent, useEffect, useState } from "react";

import type { PageProps } from "../App";
import { type Me, type Outcome, me, post, tokenFromHash } from "../lib/api";
import type { MessageKey } from "../lib/i18n";

function useStatus() {
  const [status, setStatus] = useState<{ ok: boolean; key: MessageKey } | null>(null);
  const [busy, setBusy] = useState(false);
  return { status, setStatus, busy, setBusy };
}

function Status({
  status,
  say,
}: { status: { ok: boolean; key: MessageKey } | null } & Pick<PageProps, "say">) {
  if (!status) return null;
  return <p role={status.ok ? "status" : "alert"}>{say(status.key)}</p>;
}

function fields(event: FormEvent<HTMLFormElement>): Record<string, string> {
  event.preventDefault();
  const data = new FormData(event.currentTarget);
  return Object.fromEntries([...data.entries()].map(([k, v]) => [k, String(v)]));
}

const common: Partial<Record<Outcome, MessageKey>> = {
  invalid: "invalidInput",
  "too-many": "tooMany",
  unavailable: "unavailable",
};

export function Home({ say }: PageProps) {
  const [user, setUser] = useState<Me | null | "unavailable" | undefined>(undefined);
  useEffect(() => {
    void me().then(setUser);
  }, []);
  if (user === undefined) return null;
  if (user === "unavailable") return <p role="alert">{say("unavailable")}</p>;
  if (user === null) {
    return (
      <>
        <p>{say("signedOut")}</p>
        <nav>
          <a href="/sign-in">{say("signIn")}</a>
          <a href="/sign-up">{say("signUp")}</a>
        </nav>
      </>
    );
  }
  const signOut = async () => {
    await post("/api/auth/sign-out", {});
    window.location.assign("/");
  };
  return (
    <>
      <p>{say("signedInAs", { email: user.email })}</p>
      <button type="button" onClick={() => void signOut()}>
        {say("signOut")}
      </button>
    </>
  );
}

export function SignUp({ say }: PageProps) {
  const { status, setStatus, busy, setBusy } = useStatus();
  const submit = async (event: FormEvent<HTMLFormElement>) => {
    const { email = "", password = "" } = fields(event);
    setBusy(true);
    const result = await post("/api/auth/sign-up", { email, password });
    setBusy(false);
    setStatus(
      result === "ok"
        ? { ok: true, key: "signUpDone" }
        : { ok: false, key: common[result] ?? "unavailable" },
    );
  };
  return (
    <form onSubmit={(e) => void submit(e)}>
      <label>
        {say("email")}
        <input name="email" type="email" autoComplete="email" required maxLength={320} />
      </label>
      <label>
        {say("password")}
        <input
          name="password"
          type="password"
          autoComplete="new-password"
          required
          minLength={12}
        />
      </label>
      <button type="submit" disabled={busy}>
        {say("signUp")}
      </button>
      <Status status={status} say={say} />
      <a href="/sign-in">{say("signIn")}</a>
    </form>
  );
}

export function SignIn({ say }: PageProps) {
  const { status, setStatus, busy, setBusy } = useStatus();
  const submit = async (event: FormEvent<HTMLFormElement>) => {
    const { email = "", password = "" } = fields(event);
    setBusy(true);
    const result = await post("/api/auth/sign-in", { email, password });
    setBusy(false);
    if (result === "ok") {
      window.location.assign("/");
      return;
    }
    const byOutcome: Partial<Record<Outcome, MessageKey>> = {
      ...common,
      unauthorized: "wrongCredentials",
      forbidden: "notVerified",
    };
    setStatus({ ok: false, key: byOutcome[result] ?? "unavailable" });
  };
  return (
    <form onSubmit={(e) => void submit(e)}>
      <label>
        {say("email")}
        <input name="email" type="email" autoComplete="email" required maxLength={320} />
      </label>
      <label>
        {say("password")}
        <input name="password" type="password" autoComplete="current-password" required />
      </label>
      <button type="submit" disabled={busy}>
        {say("signIn")}
      </button>
      <Status status={status} say={say} />
      <nav>
        <a href="/sign-up">{say("signUp")}</a>
        <a href="/forgot-password">{say("forgotPassword")}</a>
      </nav>
    </form>
  );
}

/** Read the link's token once, and take it out of the address bar. */
function useLinkToken(): string | null | undefined {
  const [token, setToken] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    const found = tokenFromHash(window.location.hash);
    window.history.replaceState(null, "", window.location.pathname);
    setToken(found);
  }, []);
  return token;
}

export function Verify({ say }: PageProps) {
  const token = useLinkToken();
  const [result, setResult] = useState<MessageKey | null>(null);
  useEffect(() => {
    if (token === undefined) return;
    if (token === null) {
      setResult("linkInvalid");
      return;
    }
    void post("/api/auth/verify", { token }).then((r) =>
      setResult(
        r === "ok" ? "verified" : r === "not-found" ? "linkInvalid" : (common[r] ?? "unavailable"),
      ),
    );
  }, [token]);
  if (!result) return <p role="status">{say("verifying")}</p>;
  return (
    <>
      <p role={result === "verified" ? "status" : "alert"}>{say(result)}</p>
      <a href="/sign-in">{say("signIn")}</a>
    </>
  );
}

export function Forgot({ say }: PageProps) {
  const { status, setStatus, busy, setBusy } = useStatus();
  const submit = async (event: FormEvent<HTMLFormElement>) => {
    const { email = "" } = fields(event);
    setBusy(true);
    const result = await post("/api/auth/password-reset", { email });
    setBusy(false);
    setStatus(
      result === "ok"
        ? { ok: true, key: "resetRequested" }
        : { ok: false, key: common[result] ?? "unavailable" },
    );
  };
  return (
    <form onSubmit={(e) => void submit(e)}>
      <label>
        {say("email")}
        <input name="email" type="email" autoComplete="email" required maxLength={320} />
      </label>
      <button type="submit" disabled={busy}>
        {say("sendResetLink")}
      </button>
      <Status status={status} say={say} />
    </form>
  );
}

export function Reset({ say }: PageProps) {
  const token = useLinkToken();
  const { status, setStatus, busy, setBusy } = useStatus();
  if (token === undefined) return null;
  if (token === null) return <p role="alert">{say("linkInvalid")}</p>;
  const submit = async (event: FormEvent<HTMLFormElement>) => {
    const { password = "" } = fields(event);
    setBusy(true);
    const result = await post("/api/auth/password-reset/confirm", { token, password });
    setBusy(false);
    const byOutcome: Partial<Record<Outcome, MessageKey>> = {
      ...common,
      "not-found": "linkInvalid",
    };
    setStatus(
      result === "ok"
        ? { ok: true, key: "resetDone" }
        : { ok: false, key: byOutcome[result] ?? "unavailable" },
    );
  };
  return (
    <form onSubmit={(e) => void submit(e)}>
      <h2>{say("resetTitle")}</h2>
      <label>
        {say("password")}
        <input
          name="password"
          type="password"
          autoComplete="new-password"
          required
          minLength={12}
        />
      </label>
      <button type="submit" disabled={busy}>
        {say("savePassword")}
      </button>
      <Status status={status} say={say} />
      <a href="/sign-in">{say("signIn")}</a>
    </form>
  );
}
