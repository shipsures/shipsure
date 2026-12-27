// Shared class names for the platform's look (app/globals.css holds the
// tokens). Plain strings, so server and client components use the same.

const control =
  "inline-flex items-center justify-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-55";

/** The main action of a form or area. */
export const primary = `${control} bg-harbour text-white hover:bg-harbour-deep`;
/** Every other action. */
export const secondary = `${control} border border-line bg-paper text-ink hover:border-slate hover:bg-mist`;
/** An action that removes or ends something. */
export const danger = `${control} border border-danger/40 bg-paper text-danger hover:bg-danger-tint`;

/** Text boxes and selects. */
export const field =
  "w-full rounded-lg border border-line bg-paper px-3 py-2 text-base text-ink placeholder:text-slate/70 hover:border-slate";
/** A field's label text. */
export const label = "text-sm font-medium text-ink";

/** A white surface on the fjord ground. */
export const panel = "rounded-2xl border border-line bg-paper";
/** A panel's padding. */
export const pad = "p-5 sm:p-6";

/** A section heading inside the page. */
export const heading = "text-lg font-semibold text-ink";
/** Supporting text. */
export const muted = "text-sm text-slate";

/** A page's width and padding. */
export const page = "mx-auto w-full max-w-5xl px-5 py-8 sm:px-8 sm:py-10";
