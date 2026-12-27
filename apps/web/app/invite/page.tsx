// Accept an invitation. The token is in the link's fragment (`/invite#…`),
// which the browser never sends to a server; the client component reads
// it and hands it to the accept action.
import { t } from "@/lib/i18n";
import { requestContext } from "@/lib/request";

import { Mark } from "../shell";
import { pad, panel } from "../ui";
import { AcceptInvitation } from "./accept-invitation";

export const dynamic = "force-dynamic";

export default async function InvitePage() {
  const { locale } = await requestContext();
  return (
    <main className="grid min-h-screen place-items-center px-5 py-10">
      <div className={`${panel} ${pad} flex w-full max-w-md flex-col gap-5`}>
        <Mark className="size-10" />
        <h1 className="text-2xl font-bold">{t(locale, "acceptTitle")}</h1>
        <AcceptInvitation
          text={{
            accept: t(locale, "accept"),
            accepting: t(locale, "accepting"),
            missing: t(locale, "invitationMissing"),
            signIn: t(locale, "signIn"),
            signInToAccept: t(locale, "signInToAccept"),
          }}
        />
      </div>
    </main>
  );
}
