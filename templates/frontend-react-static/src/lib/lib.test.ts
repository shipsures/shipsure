import { describe, expect, it } from "vitest";

import en from "../messages/en.json";
import sv from "../messages/sv.json";
import { me, outcome, post, tokenFromHash } from "./api";
import { pickLocale, t } from "./i18n";

function fakeFetch(status: number, body: unknown = {}): typeof fetch {
  return (async () => new Response(JSON.stringify(body), { status })) as typeof fetch;
}

describe("messages", () => {
  it("have the same keys in Swedish and English", () => {
    expect(Object.keys(en).sort()).toEqual(Object.keys(sv).sort());
  });
  it("default to Swedish and fill placeholders", () => {
    expect(pickLocale([])).toBe("sv");
    expect(pickLocale(["de-DE", "en-GB", "sv"])).toBe("en");
    expect(pickLocale(["sv-SE", "en"])).toBe("sv");
    expect(t("sv", "signedInAs", { email: "a" })).toBe("Inloggad som a");
    expect(t("en", "signedInAs")).toBe("Signed in as {email}");
  });
});

describe("api", () => {
  it("maps statuses", () => {
    expect([200, 202, 204, 400, 401, 403, 404, 429, 500, 503].map(outcome)).toEqual([
      "ok",
      "ok",
      "ok",
      "invalid",
      "unauthorized",
      "forbidden",
      "not-found",
      "too-many",
      "unavailable",
      "unavailable",
    ]);
  });
  it("posts JSON and survives network failures", async () => {
    expect(await post("/x", {}, fakeFetch(202))).toBe("ok");
    const failing = (async () => {
      throw new Error("down");
    }) as typeof fetch;
    expect(await post("/x", {}, failing)).toBe("unavailable");
    expect(await me(failing)).toBe("unavailable");
  });
  it("reads the signed-in user only when the answer is well formed", async () => {
    const user = { id: "1", email: "a", role: "member" };
    expect(await me(fakeFetch(200, user))).toEqual(user);
    expect(await me(fakeFetch(401))).toBeNull();
    expect(await me(fakeFetch(500))).toBe("unavailable");
    expect(await me(fakeFetch(200, { id: "1", email: "a", role: "root" }))).toBe("unavailable");
  });
  it("takes only a well-formed token from the fragment", () => {
    const token = "ab".repeat(32);
    expect(tokenFromHash(`#${token}`)).toBe(token);
    expect(tokenFromHash(token)).toBe(token);
    for (const bad of ["", "#", "#xyz", `#${token}0`, `#${token.toUpperCase()}`]) {
      expect(tokenFromHash(bad)).toBeNull();
    }
  });
});
