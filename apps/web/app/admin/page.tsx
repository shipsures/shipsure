// Platform administration: invite testers. The API allows it only to a
// platform admin who signs in with an authenticator app; everyone else
// sees the form but every attempt is refused with an explanation.
import Link from "next/link";

import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { ActionForm, input } from "../action-form";
import { inviteTester } from "../actions";

export const dynamic = "force-dynamic";

export default async function AdminPage() {
  const { locale } = await requestContext();
  return (
    <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
      <Link href="/" className="w-fit underline">
        {t(locale, "back")}
      </Link>
      <h1 className="text-2xl font-semibold">{t(locale, "adminTitle")}</h1>
      <section aria-labelledby="testers" className="flex flex-col gap-3">
        <h2 id="testers" className="text-xl font-semibold">
          {t(locale, "inviteTester")}
        </h2>
        <ActionForm action={inviteTester} submitLabel={t(locale, "invite")}>
          <label className="flex flex-col gap-1">
            <span>{t(locale, "email")}</span>
            <input name="email" type="email" required maxLength={320} className={input} />
          </label>
        </ActionForm>
      </section>
    </main>
  );
}
