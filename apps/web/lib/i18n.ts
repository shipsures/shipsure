// Customer-facing text lives in message files, Swedish first, English second
// (decision 0012). No hard-coded strings in components.
import en from "@/messages/en.json";
import sv from "@/messages/sv.json";

export type Locale = "sv" | "en";
export type MessageKey = keyof typeof sv;

const catalogs: Record<Locale, Record<MessageKey, string>> = { sv, en };

/** Swedish unless the browser prefers English over Swedish. */
export function pickLocale(acceptLanguage: string | null): Locale {
  if (!acceptLanguage) return "sv";
  const ranked = acceptLanguage
    .split(",")
    .map((part) => {
      const [tag = "", ...params] = part.trim().toLowerCase().split(";");
      const q = params.map((p) => p.trim()).find((p) => p.startsWith("q="));
      const weight = q ? Number(q.slice(2)) : 1;
      return { lang: tag.split("-")[0], weight: Number.isFinite(weight) ? weight : 0 };
    })
    .filter((x) => x.weight > 0)
    .sort((a, b) => b.weight - a.weight);
  for (const { lang } of ranked) {
    if (lang === "sv") return "sv";
    if (lang === "en") return "en";
  }
  return "sv";
}

/** The message for `key`, with `{name}` placeholders filled from `values`. */
export function t(locale: Locale, key: MessageKey, values: Record<string, string> = {}): string {
  return catalogs[locale][key].replace(
    /\{(\w+)\}/g,
    (match, name: string) => values[name] ?? match,
  );
}
