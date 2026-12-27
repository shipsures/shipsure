// Home: sign in, or the signed-in person's workspaces and a form to create
// one. Rendered on the server from authenticated API calls; no token
// reaches the browser (decision 0027).
import Link from "next/link";

import { WorkspacePage, callApi, fetchMe } from "@/lib/api";
import { type Locale, t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { ActionForm } from "./action-form";
import { createWorkspace } from "./actions";
import { roleLabel } from "./roles";
import { Shell } from "./shell";
import { field, heading, label, muted, pad, page, panel, primary } from "./ui";

export const dynamic = "force-dynamic";

/** What the product does, for someone who is not signed in. */
function Welcome({ locale }: { locale: Locale }) {
  const points = ["homePointChat", "homePointPreview", "homePointUndo"] as const;
  return (
    <div className="grid gap-10 py-6 lg:grid-cols-[1.25fr_1fr] lg:items-center lg:py-14">
      <div className="flex flex-col gap-6">
        <h1 className="max-w-[16ch] text-3xl font-bold text-ink sm:text-[3.25rem] sm:leading-[1.05]">
          {t(locale, "homeHeadline")}
        </h1>
        <p className="max-w-[52ch] text-lg text-slate">{t(locale, "homeLead")}</p>
        <div className="flex flex-col gap-3 rounded-2xl border border-line bg-paper p-5 sm:w-fit sm:flex-row sm:items-center sm:gap-5">
          <a href="/v1/auth/login?return_to=%2F" className={`${primary} px-6 py-3 text-base`}>
            {t(locale, "signIn")}
          </a>
          <div className="text-sm">
            <p className="font-medium text-ink">{t(locale, "signedOut")}</p>
            <p className="text-slate">{t(locale, "homeTesters")}</p>
          </div>
        </div>
      </div>
      <BuilderSketch points={points.map((k) => t(locale, k))} />
    </div>
  );
}

/** A quiet drawing of the builder: a chat beside a preview. */
function BuilderSketch({ points }: { points: string[] }) {
  return (
    <figure className="relative">
      <div aria-hidden="true" className={`${panel} overflow-hidden shadow-[0_1px_0_#d3dcdf]`}>
        <div className="flex items-center gap-1.5 border-b border-line px-4 py-3">
          <span className="size-2.5 rounded-full bg-line" />
          <span className="size-2.5 rounded-full bg-line" />
          <span className="size-2.5 rounded-full bg-line" />
        </div>
        <div className="grid grid-cols-[0.9fr_1.1fr]">
          <div className="flex flex-col gap-2.5 border-r border-line p-4">
            <span className="ml-auto h-7 w-4/5 rounded-xl rounded-br-sm bg-harbour" />
            <span className="h-7 w-3/4 rounded-xl rounded-bl-sm bg-mist" />
            <span className="ml-auto h-7 w-3/5 rounded-xl rounded-br-sm bg-harbour" />
            <span className="mt-1 flex items-center gap-2 rounded-lg bg-signal-tint px-2.5 py-2">
              <span className="size-2 rounded-full bg-signal" />
              <span className="h-2 w-2/3 rounded bg-signal/40" />
            </span>
          </div>
          <div className="flex flex-col gap-3 p-4">
            <span className="h-16 rounded-lg bg-harbour-tint" />
            <span className="h-2.5 w-3/4 rounded bg-mist" />
            <span className="h-2.5 w-1/2 rounded bg-mist" />
            <span className="grid grid-cols-3 gap-2">
              <span className="h-10 rounded-md bg-mist" />
              <span className="h-10 rounded-md bg-mist" />
              <span className="h-10 rounded-md bg-mist" />
            </span>
          </div>
        </div>
      </div>
      <figcaption>
        <ul className="mt-5 flex flex-col gap-2 text-sm text-ink">
          {points.map((p) => (
            <li key={p} className="flex items-start gap-2.5">
              <svg viewBox="0 0 16 16" aria-hidden="true" className="mt-0.5 size-4 shrink-0">
                <path
                  d="M3.5 8.5l3 3 6-7"
                  fill="none"
                  strokeWidth="2"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  className="stroke-harbour"
                />
              </svg>
              {p}
            </li>
          ))}
        </ul>
      </figcaption>
    </figure>
  );
}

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
    <>
      <Shell locale={locale} signedIn={me.kind === "signed-in"} />
      <main className={page}>
        {me.kind === "signed-out" && <Welcome locale={locale} />}
        {me.kind === "unavailable" && (
          <p role="alert" className={`${panel} ${pad} text-danger`}>
            {t(locale, "unavailable")}
          </p>
        )}
        {me.kind === "signed-in" && (
          <div className="flex flex-col gap-8">
            <div className="flex flex-col gap-1">
              <h1 id="workspaces" className="text-2xl font-bold">
                {t(locale, "workspacesTitle")}
              </h1>
              <p className={muted}>
                {t(locale, "signedInAs", { subject: me.me.subject })}. {t(locale, "workspacesLead")}
              </p>
            </div>
            <div className="grid gap-6 lg:grid-cols-[1.6fr_1fr] lg:items-start">
              <section aria-labelledby="workspaces" className={panel}>
                {workspaces?.kind === "ok" &&
                  (workspaces.data.items.length === 0 ? (
                    <p className={`${pad} text-slate`}>{t(locale, "noWorkspaces")}</p>
                  ) : (
                    <ul className="divide-y divide-line">
                      {workspaces.data.items.map((w) => (
                        <li key={w.id}>
                          <Link
                            href={`/workspaces/${w.id}`}
                            className="group flex items-center gap-4 px-5 py-4 first:rounded-t-2xl last:rounded-b-2xl hover:bg-fjord sm:px-6"
                          >
                            <span
                              aria-hidden="true"
                              className="grid size-10 shrink-0 place-items-center rounded-xl bg-harbour-tint text-base font-bold text-harbour-deep"
                            >
                              {w.name.trim().charAt(0).toUpperCase()}
                            </span>
                            <span className="min-w-0 flex-1">
                              <span className="block truncate font-semibold text-ink group-hover:underline">
                                {w.name}
                              </span>
                              <span className="block text-sm text-slate">
                                {roleLabel(locale, w.role)}
                              </span>
                            </span>
                            <svg
                              viewBox="0 0 16 16"
                              aria-hidden="true"
                              className="size-4 shrink-0 text-slate"
                            >
                              <path
                                d="M6 3.5L10.5 8 6 12.5"
                                fill="none"
                                stroke="currentColor"
                                strokeWidth="1.8"
                                strokeLinecap="round"
                                strokeLinejoin="round"
                              />
                            </svg>
                          </Link>
                        </li>
                      ))}
                    </ul>
                  ))}
                {workspaces?.kind === "refused" && (
                  <p role="alert" className={pad}>
                    {t(locale, "noAccess")}
                  </p>
                )}
                {workspaces?.kind === "unavailable" && (
                  <p role="alert" className={`${pad} text-danger`}>
                    {t(locale, "unavailable")}
                  </p>
                )}
              </section>
              {workspaces?.kind === "ok" && (
                <section aria-labelledby="create" className={`${panel} ${pad} flex flex-col gap-4`}>
                  <div>
                    <h2 id="create" className={heading}>
                      {t(locale, "createWorkspace")}
                    </h2>
                    <p className={muted}>{t(locale, "createWorkspaceLead")}</p>
                  </div>
                  <ActionForm action={createWorkspace} submitLabel={t(locale, "createWorkspace")}>
                    <input type="hidden" name="key" value={crypto.randomUUID()} />
                    <label className="flex flex-col gap-1.5">
                      <span className={label}>{t(locale, "workspaceName")}</span>
                      <input name="name" required maxLength={100} className={field} />
                    </label>
                  </ActionForm>
                </section>
              )}
            </div>
          </div>
        )}
      </main>
    </>
  );
}
