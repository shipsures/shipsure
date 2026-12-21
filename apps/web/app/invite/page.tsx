// Accept an invitation. The token is in the link's fragment (`/invite#…`),
// which the browser never sends to a server; the client component reads
// it and hands it to the accept action.
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { AcceptInvitation } from "./accept-invitation";

export const dynamic = "force-dynamic";

export default async function InvitePage() {
  const { locale } = await requestContext();
  return (
    <main className="mx-auto flex max-w-xl flex-col gap-6 p-8">
      <h1 className="text-2xl font-semibold">{t(locale, "acceptTitle")}</h1>
      <AcceptInvitation
        text={{
          accept: t(locale, "accept"),
          accepting: t(locale, "accepting"),
          missing: t(locale, "invitationMissing"),
          signIn: t(locale, "signIn"),
          signInToAccept: t(locale, "signInToAccept"),
        }}
      />
    </main>
  );
}
