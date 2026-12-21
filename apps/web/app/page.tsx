// Home: sign in, or the signed-in person's workspaces and a form to create
// one. Rendered on the server from authenticated API calls; no token
// reaches the browser (decision 0027).
import Link from "next/link";

import { WorkspacePage, callApi, fetchMe } from "@/lib/api";
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { ActionForm, button, input } from "./action-form";
import { createWorkspace } from "./actions";
import { roleLabel } from "./roles";

export const dynamic = "force-dynamic";

export default async function Home() {
  const ctx = await requestContext();
  const { locale } = ctx;
  const me = await fetchMe(ctx.apiBase, ctx.sessionId);
  const workspaces =
    me.kind === "signed-in"
      ? await callApi(ctx.apiBase, "/v1/workspaces?limit=100", {
          sessionId: ctx.sessionId,
          schema: WorkspacePage,
        })
      : null;

  return (
    <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
      <h1 className="text-2xl font-semibold">{t(locale, "title")}</h1>
      {me.kind === "signed-in" && (
        <>
          <p>{t(locale, "signedInAs", { subject: me.me.subject })}</p>
          <section aria-labelledby="workspaces" className="flex flex-col gap-3">
            <h2 id="workspaces" className="text-xl font-semibold">
              {t(locale, "workspacesTitle")}
            </h2>
            {workspaces?.kind === "ok" &&
              (workspaces.data.items.length === 0 ? (
                <p>{t(locale, "noWorkspaces")}</p>
              ) : (
                <ul className="flex flex-col gap-1">
                  {workspaces.data.items.map((w) => (
                    <li key={w.id}>
                      <Link href={`/workspaces/${w.id}`} className="underline">
                        {w.name}
                      </Link>{" "}
                      <span className="text-neutral-600">({roleLabel(locale, w.role)})</span>
                    </li>
                  ))}
                </ul>
              ))}
            {workspaces?.kind === "refused" && <p role="alert">{t(locale, "noAccess")}</p>}
            {workspaces?.kind === "unavailable" && <p role="alert">{t(locale, "unavailable")}</p>}
          </section>
          {workspaces?.kind === "ok" && (
            <section aria-labelledby="create" className="flex flex-col gap-3">
              <h2 id="create" className="text-xl font-semibold">
                {t(locale, "createWorkspace")}
              </h2>
              <ActionForm action={createWorkspace} submitLabel={t(locale, "createWorkspace")}>
                <input type="hidden" name="key" value={crypto.randomUUID()} />
                <label className="flex flex-col gap-1">
                  <span>{t(locale, "workspaceName")}</span>
                  <input name="name" required maxLength={100} className={input} />
                </label>
              </ActionForm>
            </section>
          )}
          <Link href="/admin" className="w-fit underline">
            {t(locale, "adminLink")}
          </Link>
          <form method="post" action="/v1/auth/logout">
            <button type="submit" className={button}>
              {t(locale, "signOut")}
            </button>
          </form>
        </>
      )}
      {me.kind === "signed-out" && (
        <>
          <p>{t(locale, "signedOut")}</p>
          <a href="/v1/auth/login?return_to=%2F" className={`w-fit ${button}`}>
            {t(locale, "signIn")}
          </a>
        </>
      )}
      {me.kind === "unavailable" && <p role="alert">{t(locale, "unavailable")}</p>}
    </main>
  );
}
