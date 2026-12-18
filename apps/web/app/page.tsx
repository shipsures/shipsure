// The thin slice's page: rendered on the server from an authenticated API
// call. Sign-in and sign-out are plain links and forms to the API's
// /v1/auth routes on the same origin; no token reaches the browser.
import { cookies, headers } from "next/headers";

import { SESSION_COOKIE, fetchMe } from "@/lib/api";
import { pickLocale, t } from "@/lib/i18n";

export const dynamic = "force-dynamic";

export default async function Home() {
  const locale = pickLocale((await headers()).get("accept-language"));
  const apiBase = process.env.API_INTERNAL_URL ?? "http://127.0.0.1:8080";
  const result = await fetchMe(apiBase, (await cookies()).get(SESSION_COOKIE)?.value);

  return (
    <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
      <h1 className="text-2xl font-semibold">{t(locale, "title")}</h1>
      {result.kind === "signed-in" && (
        <>
          <p>{t(locale, "signedInAs", { subject: result.me.subject })}</p>
          <form method="post" action="/v1/auth/logout">
            <button
              type="submit"
              className="rounded bg-neutral-900 px-4 py-2 text-white focus-visible:outline-2 focus-visible:outline-offset-2"
            >
              {t(locale, "signOut")}
            </button>
          </form>
        </>
      )}
      {result.kind === "signed-out" && (
        <>
          <p>{t(locale, "signedOut")}</p>
          <a
            href="/v1/auth/login?return_to=%2F"
            className="w-fit rounded bg-neutral-900 px-4 py-2 text-white focus-visible:outline-2 focus-visible:outline-offset-2"
          >
            {t(locale, "signIn")}
          </a>
        </>
      )}
      {result.kind === "unavailable" && <p role="alert">{t(locale, "unavailable")}</p>}
    </main>
  );
}
