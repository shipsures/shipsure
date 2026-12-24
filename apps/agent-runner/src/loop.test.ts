import { describe, expect, it } from "vitest";

import { LoopGuard, MAX_STEPS, failureSignature, stableJson } from "./loop.js";

describe("loop detection (0044 §3)", () => {
  it("stops on the same call three times in a row", () => {
    const g = new LoopGuard();
    g.call("read_file", { path: "a" });
    g.call("read_file", { path: "a" });
    expect(g.stopped).toBeNull();
    g.call("read_file", { path: "a" });
    expect(g.stopped).toBe("repeated-call");
  });

  it("counts equal inputs as equal whatever their key order", () => {
    const g = new LoopGuard();
    g.call("t", { a: 1, b: [1, { c: 2, d: 3 }] });
    g.call("t", { b: [1, { d: 3, c: 2 }], a: 1 });
    g.call("t", { a: 1, b: [1, { c: 2, d: 3 }] });
    expect(g.stopped).toBe("repeated-call");
  });

  it("does not stop when calls differ", () => {
    const g = new LoopGuard();
    for (let i = 0; i < 10; i++) g.call("read_file", { path: String(i % 2) });
    expect(g.stopped).toBeNull();
  });

  it("stops after 25 steps", () => {
    const g = new LoopGuard();
    for (let i = 0; i < MAX_STEPS - 1; i++) g.call("x", { i });
    expect(g.stopped).toBeNull();
    g.call("x", { i: "last" });
    expect(g.stopped).toBe("steps");
  });

  it("stops on the same failing test three times, not when it changes or passes", () => {
    const g = new LoopGuard();
    g.failure("a");
    g.failure("a");
    g.passed();
    g.failure("a");
    g.failure("b");
    g.failure("a");
    expect(g.stopped).toBeNull();
    g.failure("a");
    g.failure("a");
    expect(g.stopped).toBe("repeated-failure");
  });

  it("gives a failure the same signature whatever its timings", () => {
    const one = "running 3 tests\ntest x ... FAILED\nerror: test failed in 1.23s\nok line";
    const two = "running 3 tests\ntest x ... FAILED\nerror: test failed in 4.56s\nother ok line";
    expect(failureSignature(one)).toBe(failureSignature(two));
    expect(failureSignature("test y ... FAILED")).not.toBe(failureSignature(one));
    expect(stableJson(undefined)).toBe("null");
  });
});
