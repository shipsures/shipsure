import { describe, expect, it } from "vitest";

import en from "@/messages/en.json";
import sv from "@/messages/sv.json";

import { pickLocale, t } from "./i18n";

describe("pickLocale", () => {
  it("defaults to Swedish", () => {
    expect(pickLocale(null)).toBe("sv");
    expect(pickLocale("")).toBe("sv");
    expect(pickLocale("de-DE,fr;q=0.8")).toBe("sv");
  });
  it("follows the browser's ranking between Swedish and English", () => {
    expect(pickLocale("en-GB,en;q=0.9")).toBe("en");
    expect(pickLocale("en;q=0.5,sv;q=0.9")).toBe("sv");
    expect(pickLocale("de,en;q=0.7,sv;q=0.3")).toBe("en");
    expect(pickLocale("sv-SE")).toBe("sv");
    expect(pickLocale("en;q=0,sv;q=0.1")).toBe("sv");
  });
});

describe("messages", () => {
  it("have the same keys in Swedish and English", () => {
    expect(Object.keys(en).sort()).toEqual(Object.keys(sv).sort());
  });
  it("fill placeholders", () => {
    expect(t("sv", "signedInAs", { subject: "user-1" })).toBe("Inloggad som user-1");
    expect(t("en", "signedInAs", {})).toBe("Signed in as {subject}");
  });
});
