// The app's pages. A tiny router: one component per path. Static hosting
// serves index.html for every path, so links work when opened directly.
import { type ReactNode, useMemo } from "react";

import { pickLocale, t, type Locale, type MessageKey } from "./lib/i18n";
import { Forgot, Home, Reset, SignIn, SignUp, Verify } from "./pages/auth";

export type PageProps = {
  locale: Locale;
  say: (key: MessageKey, values?: Record<string, string>) => string;
};

const routes: Record<string, (props: PageProps) => ReactNode> = {
  "/": Home,
  "/sign-in": SignIn,
  "/sign-up": SignUp,
  "/verify-email": Verify,
  "/forgot-password": Forgot,
  "/reset-password": Reset,
};

export function App() {
  const locale = useMemo(() => pickLocale(navigator.languages ?? [navigator.language]), []);
  const say = (key: MessageKey, values?: Record<string, string>) => t(locale, key, values);
  document.documentElement.lang = locale;
  const Page = routes[window.location.pathname] ?? Home;
  return (
    <main>
      <h1>{say("title")}</h1>
      <Page locale={locale} say={say} />
    </main>
  );
}
