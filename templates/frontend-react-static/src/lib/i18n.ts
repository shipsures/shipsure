// Customer-facing text lives in message files: Swedish first, English
// second. No hard-coded strings in components.
import en from "../messages/en.json";
import sv from "../messages/sv.json";

export type Locale = "sv" | "en";
export type MessageKey = keyof typeof sv;

const catalogs: Record<Locale, Record<MessageKey, string>> = { sv, en };

/** Swedish unless the browser prefers English over Swedish. */
export function pickLocale(languages: readonly string[]): Locale {
  for (const tag of languages) {
    const lang = tag.toLowerCase().split("-")[0];
    if (lang === "sv") return "sv";
    if (lang === "en") return "en";
  }
  return "sv";
}

/** The message for `key`, with `{name}` placeholders filled. */
export function t(locale: Locale, key: MessageKey, values: Record<string, string> = {}): string {
  return catalogs[locale][key].replace(
    /\{(\w+)\}/g,
    (match, name: string) => values[name] ?? match,
  );
}
