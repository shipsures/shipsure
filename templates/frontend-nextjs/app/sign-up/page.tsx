import { t } from "@/lib/i18n";
import { pageLocale } from "@/lib/request";

import { SignUp } from "../auth-forms";

export default async function Page() {
  const locale = await pageLocale();
  return (
    <main>
      <h1>{t(locale, "title")}</h1>
      <SignUp locale={locale} />
    </main>
  );
}
