// What the runner itself says to the customer, in Swedish and English
// (AGENTS.md §11: customer-facing text through message files; no code or
// cloud terms). The agent's own replies come from the model.

import type { StopReason } from "./loop.js";

export type Language = "sv" | "en";

export const MESSAGES = {
  sv: {
    budget_session:
      "AI-arbetet är pausat: den här sessionen har använt hela sin AI-budget. Starta en ny session för att fortsätta.",
    budget_workspace:
      "AI-arbetet är pausat: arbetsytan har använt hela sin AI-budget för den här månaden. Det fortsätter nästa månad.",
    budget_platform:
      "AI-arbetet är pausat för alla just nu: månadens AI-budget är slut. Det fortsätter nästa månad.",
    stopped_steps:
      "Det här blev för stort för en enda förfrågan, så jag hann inte bli klar. Inget har sparats ännu. Be gärna om en del i taget, till exempel en sida eller en funktion.",
    stopped_repeated:
      "Jag kommer inte vidare: samma sak misslyckas om och om igen. Kan du beskriva lite närmare hur det ska fungera?",
    stopped_protected:
      "Det här kräver en ändring i appens grundinställningar eller databas, och sådana ändringar går inte att göra ännu: de måste godkännas av en granskare, och den funktionen finns inte än. Inget har sparats. Jag kan bygga det som går utan den ändringen, om du vill.",
    unavailable: "AI-tjänsten svarar inte just nu. Försök igen om en liten stund.",
    failed: "Något gick fel när jag arbetade med det här. Inget har ändrats. Försök gärna igen.",
  },
  en: {
    budget_session:
      "AI work is paused: this session has used its whole AI budget. Start a new session to continue.",
    budget_workspace:
      "AI work is paused: the workspace has used its whole AI budget for this month. It continues next month.",
    budget_platform:
      "AI work is paused for everyone right now: this month's AI budget is used up. It continues next month.",
    stopped_steps:
      "This was too big for one request, so I did not finish. Nothing has been saved yet. Please ask for one part at a time, for example one page or one feature.",
    stopped_repeated:
      "I am stuck: the same thing keeps failing. Could you describe a bit more how it should work?",
    stopped_protected:
      "This needs a change to the app's basic settings or its database, and such changes are not possible yet: a reviewer must approve them, and that is not available yet. Nothing has been saved. I can build what works without that change, if you like.",
    unavailable: "The AI service is not answering right now. Please try again in a little while.",
    failed: "Something went wrong while I worked on this. Nothing was changed. Please try again.",
  },
} as const satisfies Record<Language, Record<string, string>>;

export type MessageKey = keyof (typeof MESSAGES)["sv"];

export function message(language: Language, key: MessageKey): string {
  return MESSAGES[language][key];
}

export function budgetMessage(language: Language, limit: string): string {
  if (limit === "session") return message(language, "budget_session");
  if (limit === "workspace") return message(language, "budget_workspace");
  return message(language, "budget_platform");
}

/** What the customer hears when the loop stopped. A repeat after a refused
 * protected file says so, instead of asking the customer to explain more. */
export function stopMessage(
  language: Language,
  reason: StopReason,
  protectedRefused = false,
): string {
  if (reason === "steps") return message(language, "stopped_steps");
  return message(language, protectedRefused ? "stopped_protected" : "stopped_repeated");
}
