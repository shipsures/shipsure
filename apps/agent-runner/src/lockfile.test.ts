import { describe, expect, it } from "vitest";

import { keepSdkSource } from "./lockfile.js";

const pinned = `[[package]]
name = "serde"
version = "1.0.230"

[[package]]
name = "shipsure-sdk"
version = "0.1.0"
source = "git+https://github.com/shipsures/shipsure?rev=abc#abc"
dependencies = [
 "hex",
]
`;
const patched = pinned.replace(
  'source = "git+https://github.com/shipsures/shipsure?rev=abc#abc"\n',
  "",
);

describe("the SDK's source in the backend lockfile", () => {
  it("is put back when the sandbox's patch removed it", () => {
    expect(keepSdkSource(pinned, patched)).toBe(pinned);
  });

  it("leaves a lockfile that still has it, or never had it, alone", () => {
    expect(keepSdkSource(pinned, pinned)).toBe(pinned);
    expect(keepSdkSource(patched, patched)).toBe(patched);
  });

  it("keeps the agent's other changes", () => {
    const added = patched.replace('version = "1.0.230"', 'version = "1.0.231"');
    expect(keepSdkSource(pinned, added)).toBe(
      pinned.replace('version = "1.0.230"', 'version = "1.0.231"'),
    );
  });
});
