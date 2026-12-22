// One workspace: its members, and for owners, inviting, changing roles and
// removing. The API decides what the caller may see and do; this page only
// hides controls the caller's role cannot use.
import Link from "next/link";
import { notFound } from "next/navigation";

import { MemberPage, ProjectPage, RubricView, Workspace, callApi } from "@/lib/api";
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { ActionForm, input } from "../../action-form";
import { changeMember, invite } from "../../actions";
import { ROLE_NAMES, roleLabel } from "../../roles";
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

  const back = (
    <Link href="/" className="w-fit underline">
      {t(locale, "back")}
    </Link>
  );
  if (workspace.kind !== "ok") {
    const key =
      workspace.kind === "signed-out"
        ? "signedOut"
        : workspace.kind === "unavailable"
          ? "unavailable"
          : "noWorkspaceAccess";
    return (
      <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
        <p role="alert">{t(locale, key)}</p>
        {back}
      </main>
    );
  }
  const owner = workspace.data.role === "owner";
  const canBuild = workspace.data.role !== "viewer";

  return (
    <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
      {back}
      <h1 className="text-2xl font-semibold">{workspace.data.name}</h1>
      <p>{t(locale, "yourRole", { role: roleLabel(locale, workspace.data.role) })}</p>

      <section aria-labelledby="projects" className="flex flex-col gap-3">
        <h2 id="projects" className="text-xl font-semibold">
          {t(locale, "projectsTitle")}
        </h2>
        {projects.kind === "ok" ? (
          projects.data.items.length === 0 ? (
            <p>{t(locale, "noProjects")}</p>
          ) : (
            <ul className="flex flex-col gap-4">
              {projects.data.items.map((p) => (
                <li key={p.id} className="flex flex-col gap-2">
                  <span>
                    {p.name}{" "}
                    <span className="text-neutral-600">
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
          <p role="alert">{t(locale, "unavailable")}</p>
        )}
      </section>

      {canBuild && rubric.kind === "ok" && (
        <section aria-labelledby="new-project" className="flex flex-col gap-3">
          <h2 id="new-project" className="text-xl font-semibold">
            {t(locale, "newProject")}
          </h2>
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

      <section aria-labelledby="members" className="flex flex-col gap-3">
        <h2 id="members" className="text-xl font-semibold">
          {t(locale, "membersTitle")}
        </h2>
        {members.kind === "ok" ? (
          <ul className="flex flex-col gap-4">
            {members.data.items.map((m) => (
              <li key={m.user_id} className="flex flex-col gap-2">
                <span>
                  {m.email} — {roleLabel(locale, m.role)}
                </span>
                {owner && (
                  <ActionForm
                    action={changeMember}
                    submitLabel={t(locale, "changeRole")}
                    className="flex flex-wrap items-end gap-2"
                  >
                    <input type="hidden" name="workspace" value={id} />
                    <input type="hidden" name="member" value={m.user_id} />
                    <label className="flex flex-col gap-1">
                      <span>{t(locale, "role")}</span>
                      <select name="role" defaultValue={m.role} className={input}>
                        {ROLE_NAMES.map((r) => (
                          <option key={r} value={r}>
                            {roleLabel(locale, r)}
                          </option>
                        ))}
                      </select>
                    </label>
                    <button
                      type="submit"
                      name="intent"
                      value="remove"
                      className="rounded border border-red-800 px-4 py-2 text-red-800 focus-visible:outline-2 focus-visible:outline-offset-2"
                    >
                      {t(locale, "remove")}
                    </button>
                  </ActionForm>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p role="alert">{t(locale, "unavailable")}</p>
        )}
      </section>

      {owner && (
        <section aria-labelledby="invite" className="flex flex-col gap-3">
          <h2 id="invite" className="text-xl font-semibold">
            {t(locale, "inviteTitle")}
          </h2>
          <ActionForm
            action={invite}
            submitLabel={t(locale, "invite")}
            linkLabel={t(locale, "acceptTitle")}
          >
            <input type="hidden" name="workspace" value={id} />
            <label className="flex flex-col gap-1">
              <span>{t(locale, "email")}</span>
              <input name="email" type="email" required maxLength={320} className={input} />
            </label>
            <label className="flex flex-col gap-1">
              <span>{t(locale, "role")}</span>
              <select name="role" defaultValue="editor" className={input}>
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
    </main>
  );
}
