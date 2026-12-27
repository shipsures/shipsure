// One workspace: its members, and for owners, inviting, changing roles and
// removing. The API decides what the caller may see and do; this page only
// hides controls the caller's role cannot use.
import Link from "next/link";
import { notFound } from "next/navigation";

import { MemberPage, ProjectPage, RubricView, Workspace, callApi } from "@/lib/api";
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { ActionForm } from "../../action-form";
import { changeMember, invite } from "../../actions";
import { ROLE_NAMES, roleLabel } from "../../roles";
import { Shell } from "../../shell";
import { danger, field, heading, label, muted, pad, page, panel } from "../../ui";
import { NewProject } from "./new-project";
import { ProjectPreview } from "./project-preview";

export const dynamic = "force-dynamic";

const WORKSPACE_ID = /^ws_[0-7][0-9a-hjkmnp-tv-z]{25}$/;

export default async function WorkspacePageView({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  if (!WORKSPACE_ID.test(id)) notFound();
  const ctx = await requestContext();
  const { locale } = ctx;
  const [workspace, members, projects, rubric] = await Promise.all([
    callApi(ctx.apiBase, `/v1/workspaces/${id}`, { sessionId: ctx.sessionId, schema: Workspace }),
    callApi(ctx.apiBase, `/v1/workspaces/${id}/members?limit=100`, {
      sessionId: ctx.sessionId,
      schema: MemberPage,
    }),
    callApi(ctx.apiBase, `/v1/workspaces/${id}/projects?limit=100`, {
      sessionId: ctx.sessionId,
      schema: ProjectPage,
    }),
    callApi(ctx.apiBase, "/v1/stack/rubric", { sessionId: ctx.sessionId, schema: RubricView }),
  ]);

  const signedIn = Boolean(ctx.sessionId);
  if (workspace.kind !== "ok") {
    const key =
      workspace.kind === "signed-out"
        ? "signedOut"
        : workspace.kind === "unavailable"
          ? "unavailable"
          : "noWorkspaceAccess";
    return (
      <>
        <Shell
          locale={locale}
          signedIn={signedIn}
          crumbs={[{ href: "/", label: t(locale, "navHome") }]}
        />
        <main className={`${page} flex flex-col gap-4`}>
          <p role="alert" className={`${panel} ${pad}`}>
            {t(locale, key)}
          </p>
          <Link href="/" className="w-fit text-sm font-medium text-harbour underline">
            {t(locale, "back")}
          </Link>
        </main>
      </>
    );
  }
  const owner = workspace.data.role === "owner";
  const canBuild = workspace.data.role !== "viewer";

  return (
    <>
      <Shell
        locale={locale}
        signedIn={signedIn}
        crumbs={[{ href: "/", label: t(locale, "navHome") }, { label: workspace.data.name }]}
      />
      <main className={`${page} flex flex-col gap-8`}>
        <div className="flex flex-col gap-1">
          <h1 className="text-2xl font-bold">{workspace.data.name}</h1>
          <p className={muted}>
            {t(locale, "yourRole", { role: roleLabel(locale, workspace.data.role) })}
          </p>
        </div>

        <div className="grid gap-6 lg:grid-cols-[1.6fr_1fr] lg:items-start">
          <div className="flex flex-col gap-6">
            <section aria-labelledby="projects" className={panel}>
              <div className={`${pad} border-b border-line`}>
                <h2 id="projects" className={heading}>
                  {t(locale, "projectsTitle")}
                </h2>
                {canBuild && <p className={muted}>{t(locale, "projectsLead")}</p>}
              </div>
              {projects.kind === "ok" ? (
                projects.data.items.length === 0 ? (
                  <p className={`${pad} text-slate`}>{t(locale, "noProjects")}</p>
                ) : (
                  <ul className="divide-y divide-line">
                    {projects.data.items.map((p) => (
                      <li key={p.id} className="flex flex-col gap-3 px-5 py-4 sm:px-6">
                        <span className="flex flex-wrap items-baseline gap-x-2">
                          <span className="font-semibold text-ink">{p.name}</span>{" "}
                          <span className="text-sm text-slate">
                            ({t(locale, p.web_kind === "server" ? "kindServer" : "kindStatic")})
                          </span>
                        </span>
                        {canBuild && (
                          <ProjectPreview
                            workspace={id}
                            project={p.id}
                            name={p.name}
                            text={{
                              previewStart: t(locale, "previewStart"),
                              previewStarting: t(locale, "previewStarting"),
                              previewRunning: t(locale, "previewRunning"),
                              previewOpen: t(locale, "previewOpen"),
                              previewStop: t(locale, "previewStop"),
                              previewStopped: t(locale, "previewStopped"),
                              previewFailed: t(locale, "previewFailed"),
                              previewIdle: t(locale, "previewIdle"),
                              builderOpen: t(locale, "builderOpen"),
                            }}
                          />
                        )}
                      </li>
                    ))}
                  </ul>
                )
              ) : (
                <p role="alert" className={`${pad} text-danger`}>
                  {t(locale, "unavailable")}
                </p>
              )}
            </section>

            {canBuild && rubric.kind === "ok" && (
              <section
                aria-labelledby="new-project"
                className={`${panel} ${pad} flex flex-col gap-4`}
              >
                <div>
                  <h2 id="new-project" className={heading}>
                    {t(locale, "newProject")}
                  </h2>
                  <p className={muted}>{t(locale, "newProjectLead")}</p>
                </div>
                <NewProject
                  workspace={id}
                  rubric={rubric.data}
                  locale={locale}
                  text={{
                    projectName: t(locale, "projectName"),
                    answerYes: t(locale, "answerYes"),
                    answerNo: t(locale, "answerNo"),
                    answerUnsure: t(locale, "answerUnsure"),
                    showRecommendation: t(locale, "showRecommendation"),
                    weRecommend: t(locale, "weRecommend"),
                    theAlternative: t(locale, "theAlternative"),
                    costMore: t(locale, "costMore"),
                    costLess: t(locale, "costLess"),
                    costSame: t(locale, "costSame"),
                    technicalDetail: t(locale, "technicalDetail"),
                    useRecommendation: t(locale, "useRecommendation"),
                    useAlternative: t(locale, "useAlternative"),
                  }}
                />
              </section>
            )}
          </div>

          <div className="flex flex-col gap-6">
            <section aria-labelledby="members" className={panel}>
              <div className={`${pad} border-b border-line`}>
                <h2 id="members" className={heading}>
                  {t(locale, "membersTitle")}
                </h2>
                <p className={muted}>{t(locale, "membersLead")}</p>
              </div>
              {members.kind === "ok" ? (
                <ul className="divide-y divide-line">
                  {members.data.items.map((m) => (
                    <li key={m.user_id} className="flex flex-col gap-3 px-5 py-4 sm:px-6">
                      <span className="break-all text-sm">
                        <span className="font-medium text-ink">{m.email}</span>
                        <span className="text-slate"> — {roleLabel(locale, m.role)}</span>
                      </span>
                      {owner && (
                        <ActionForm
                          action={changeMember}
                          submitLabel={t(locale, "changeRole")}
                          className="flex flex-wrap items-end gap-2"
                        >
                          <input type="hidden" name="workspace" value={id} />
                          <input type="hidden" name="member" value={m.user_id} />
                          <label className="flex min-w-32 flex-1 flex-col gap-1.5">
                            <span className={label}>{t(locale, "role")}</span>
                            <select name="role" defaultValue={m.role} className={field}>
                              {ROLE_NAMES.map((r) => (
                                <option key={r} value={r}>
                                  {roleLabel(locale, r)}
                                </option>
                              ))}
                            </select>
                          </label>
                          <button type="submit" name="intent" value="remove" className={danger}>
                            {t(locale, "remove")}
                          </button>
                        </ActionForm>
                      )}
                    </li>
                  ))}
                </ul>
              ) : (
                <p role="alert" className={`${pad} text-danger`}>
                  {t(locale, "unavailable")}
                </p>
              )}
            </section>

            {owner && (
              <section aria-labelledby="invite" className={`${panel} ${pad} flex flex-col gap-4`}>
                <h2 id="invite" className={heading}>
                  {t(locale, "inviteTitle")}
                </h2>
                <ActionForm
                  action={invite}
                  submitLabel={t(locale, "invite")}
                  linkLabel={t(locale, "acceptTitle")}
                >
                  <input type="hidden" name="workspace" value={id} />
                  <label className="flex flex-col gap-1.5">
                    <span className={label}>{t(locale, "email")}</span>
                    <input name="email" type="email" required maxLength={320} className={field} />
                  </label>
                  <label className="flex flex-col gap-1.5">
                    <span className={label}>{t(locale, "role")}</span>
                    <select name="role" defaultValue="editor" className={field}>
                      {ROLE_NAMES.map((r) => (
                        <option key={r} value={r}>
                          {roleLabel(locale, r)}
                        </option>
                      ))}
                    </select>
                  </label>
                </ActionForm>
              </section>
            )}
          </div>
        </div>
      </main>
    </>
  );
}
