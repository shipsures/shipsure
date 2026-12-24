import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { moduleDocs, platformContext } from "./context.js";

const template = fileURLToPath(new URL("../../../templates/backend-rust-actix/", import.meta.url));
const catalog = fileURLToPath(new URL("../context/capabilities.md", import.meta.url));

describe("the agent's starting context", () => {
  it("holds the template's rules, the catalog and the module docs", () => {
    const text = platformContext(`${template}AGENTS.md`, catalog, `${template}backend/src/modules`);
    expect(text).toContain("Rules for the coding agent");
    expect(text).toContain("| File storage | `storage` |");
    expect(text).toContain("## The `auth` module");
    expect(text).toContain("Argon2id");
    // Module code itself is not included, only its documentation.
    expect(text).not.toContain("pub fn");
  });

  it("skips folders without a documented mod.rs", () => {
    expect(moduleDocs(`${template}backend/src`)).not.toContain("## The `bin`");
  });
});
