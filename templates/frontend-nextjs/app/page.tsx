// Start page, rendered on the server: who is signed in, from the session
// module.
import Link from "next/link";

import { t } from "@/lib/i18n";
import { pageLocale, sessionId } from "@/lib/request";
import { userForSession } from "@/lib/session";

import { SignOutButton } from "./auth-forms";

export const dynamic = "force-dynamic";

export default async function Home() {
  const locale = await pageLocale();
  const user = await userForSession(await sessionId());
  return (
    <main>
      <h1>{t(locale, "title")}</h1>
      {user === "unavailable" && <p role="alert">{t(locale, "unavailable")}</p>}
      {user === null && (
        <>
          <p>{t(locale, "signedOut")}</p>
          <nav>
            <Link href="/sign-in">{t(locale, "signIn")}</Link>
            <Link href="/sign-up">{t(locale, "signUp")}</Link>
          </nav>
        </>
      )}
      {user && user !== "unavailable" && (
        <>
          <p>{t(locale, "signedInAs", { email: user.email })}</p>
          <SignOutButton locale={locale} />
        </>
      )}
    </main>
  );
}
