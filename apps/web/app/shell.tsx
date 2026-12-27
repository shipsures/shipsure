// The bar at the top of every page: the wordmark, where you are, and for a
// signed-in person, administration and signing out. Server component.
import Link from "next/link";

import { type Locale, t } from "@/lib/i18n";

export type Crumb = { href?: string; label: string };

/** The mark: a hull on the waterline with a check for a mast. */
export function Mark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 32 32" aria-hidden="true" className={className}>
      <rect width="32" height="32" rx="9" className="fill-harbour" />
      <path
        d="M10.5 12.5l3.6 3.6 7.4-7.6"
        fill="none"
        strokeWidth="2.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        className="stroke-white"
      />
      <path d="M6.5 19h19l-3.2 5.2H9.7z" className="fill-white" />
    </svg>
  );
}

export function Shell({
  locale,
  signedIn,
  crumbs = [],
  wide = false,
}: {
  locale: Locale;
  signedIn: boolean;
  crumbs?: Crumb[];
  wide?: boolean;
}) {
  return (
    <header className="border-b border-line bg-paper">
      <div
        className={`mx-auto flex w-full items-center gap-4 px-5 py-3 sm:px-8 ${wide ? "" : "max-w-5xl"}`}
      >
        <Link href="/" className="flex shrink-0 items-center gap-2.5 rounded-lg">
          <Mark className="size-8" />
          <span className="text-lg font-bold tracking-tight text-ink">{t(locale, "title")}</span>
        </Link>
        {crumbs.length > 0 && (
          <nav aria-label={t(locale, "navLabel")} className="min-w-0 flex-1">
            <ol className="flex min-w-0 items-center gap-2 text-sm text-slate">
              {crumbs.map((c, i) => (
                <li
                  key={`${String(i)}-${c.label}`}
                  className={`min-w-0 items-center gap-2 ${i === crumbs.length - 1 ? "flex" : "hidden sm:flex"}`}
                >
                  <span aria-hidden="true" className="text-line">
                    /
                  </span>
                  {c.href ? (
                    <Link href={c.href} className="truncate rounded hover:text-ink">
                      {c.label}
                    </Link>
                  ) : (
                    <span aria-current="page" className="truncate font-medium text-ink">
                      {c.label}
                    </span>
                  )}
                </li>
              ))}
            </ol>
          </nav>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          {signedIn && (
            <>
              <Link
                href="/admin"
                className="hidden rounded-lg px-3 py-2 text-sm text-slate hover:bg-mist hover:text-ink sm:inline-flex"
              >
                {t(locale, "adminLink")}
              </Link>
              <form method="post" action="/v1/auth/logout">
                <button
                  type="submit"
                  className="rounded-lg px-3 py-2 text-sm font-medium text-ink hover:bg-mist"
                >
                  {t(locale, "signOut")}
                </button>
              </form>
            </>
          )}
        </div>
      </div>
    </header>
  );
}
