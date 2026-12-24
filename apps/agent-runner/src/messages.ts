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
      "Jag har arbetat länge med det här utan att bli klar. Kan du beskriva lite närmare vad du vill uppnå, eller dela upp det i ett mindre steg?",
    stopped_repeated:
      "Jag kommer inte vidare: samma sak misslyckas om och om igen. Kan du beskriva lite närmare hur det ska fungera?",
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
      "I have worked on this for a long time without finishing. Could you describe a bit more what you want, or split it into a smaller step?",
    stopped_repeated:
      "I am stuck: the same thing keeps failing. Could you describe a bit more how it should work?",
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

export function stopMessage(language: Language, reason: StopReason): string {
  return message(language, reason === "steps" ? "stopped_steps" : "stopped_repeated");
}
