import { describe, expect, it } from "vitest";

import { elapsed, isActivity } from "./progress";

describe("the builder's progress line", () => {
  it("takes only the five fixed kinds from the stream", () => {
    expect(isActivity({ kind: "reading", since: "2026-12-27T18:00:00Z" })).toBe(true);
    expect(isActivity({ kind: null, since: null })).toBe(false);
    expect(isActivity({ kind: "<img src=x>", since: "2026-12-27T18:00:00Z" })).toBe(false);
    expect(isActivity({ kind: "saving" })).toBe(false);
    expect(isActivity(null)).toBe(false);
  });

  it("shows waiting time in minutes and seconds", () => {
    expect(elapsed(-5)).toBe("0 s");
    expect(elapsed(45_400)).toBe("45 s");
    expect(elapsed(185_000)).toBe("3 min 05 s");
  });
});
