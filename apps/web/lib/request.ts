// What a page or server action needs about the browser request: its
// language, its session cookie, its Origin header (passed on to the API's
// CSRF check) and where the API is. Server only.
import "server-only";
import { cookies, headers } from "next/headers";

import { SESSION_COOKIE } from "@/lib/api";
import { type Locale, pickLocale } from "@/lib/i18n";

export type RequestContext = {
  locale: Locale;
  sessionId: string | undefined;
  origin: string | null;
  apiBase: string;
};

export async function requestContext(): Promise<RequestContext> {
  const h = await headers();
  return {
    locale: pickLocale(h.get("accept-language")),
    sessionId: (await cookies()).get(SESSION_COOKIE)?.value,
    origin: h.get("origin"),
    apiBase: process.env.API_INTERNAL_URL ?? "http://127.0.0.1:8080",
  };
}
