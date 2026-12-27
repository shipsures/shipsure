// Platform administration: invite testers. The API allows it only to a
// platform admin who signs in with an authenticator app; everyone else
// sees the form but every attempt is refused with an explanation.
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { ActionForm } from "../action-form";
import { inviteTester } from "../actions";
import { Shell } from "../shell";
import { field, heading, label, pad, panel } from "../ui";

export const dynamic = "force-dynamic";

export default async function AdminPage() {
  const ctx = await requestContext();
  const { locale } = ctx;
  return (
    <>
      <Shell
        locale={locale}
        signedIn={Boolean(ctx.sessionId)}
        crumbs={[{ label: t(locale, "adminTitle") }]}
      />
      <main className="mx-auto flex w-full max-w-2xl flex-col gap-6 px-5 py-8 sm:px-8 sm:py-10">
        <h1 className="text-2xl font-bold">{t(locale, "adminTitle")}</h1>
        <section aria-labelledby="testers" className={`${panel} ${pad} flex flex-col gap-4`}>
          <h2 id="testers" className={heading}>
            {t(locale, "inviteTester")}
          </h2>
          <ActionForm action={inviteTester} submitLabel={t(locale, "invite")}>
            <label className="flex flex-col gap-1.5">
              <span className={label}>{t(locale, "email")}</span>
              <input name="email" type="email" required maxLength={320} className={field} />
            </label>
          </ActionForm>
        </section>
      </main>
    </>
  );
}
