// The page's language and session cookie, read on the server.
import "server-only";
import { cookies, headers } from "next/headers";

import { type Locale, pickLocale } from "@/lib/i18n";
import { SESSION_COOKIE } from "@/lib/session";

export async function pageLocale(): Promise<Locale> {
  const accept = (await headers()).get("accept-language") ?? "";
  return pickLocale(accept.split(",").map((part) => part.split(";")[0]?.trim() ?? ""));
}

export async function sessionId(): Promise<string | undefined> {
  return (await cookies()).get(SESSION_COOKIE)?.value;
}
