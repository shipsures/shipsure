// What the agent starts every session with (decision 0044 §3; plan
// section 8): the template's rules, the capability catalog and the docs of
// the pre-built modules. All of it comes from the sandbox image, which the
// platform builds; nothing here is read from the repository.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

/** The `//!` documentation at the top of each module's `mod.rs` under
 * `modulesDir`, as `## <module>` sections. */
export function moduleDocs(modulesDir: string): string {
  const sections: string[] = [];
  const entries = readdirSync(modulesDir, { withFileTypes: true })
    .filter((e) => e.isDirectory())
    .map((e) => e.name)
    .sort();
  for (const name of entries) {
    let source: string;
    try {
      source = readFileSync(join(modulesDir, name, "mod.rs"), "utf8");
    } catch {
      continue;
    }
    const doc = source
      .split("\n")
      .filter((l) => l.startsWith("//!"))
      .map((l) => l.replace(/^\/\/! ?/, ""))
      .join("\n")
      .trim();
    if (doc.length > 0)
      sections.push(`## The \`${name}\` module (backend/src/modules/${name})\n\n${doc}`);
  }
  return sections.join("\n\n");
}

/** The trusted context: rules, catalog and module docs. */
export function platformContext(
  rulesFile: string,
  catalogFile: string,
  modulesDir: string,
): string {
  return [
    readFileSync(rulesFile, "utf8").trim(),
    readFileSync(catalogFile, "utf8").trim(),
    "# The pre-built modules",
    moduleDocs(modulesDir),
  ].join("\n\n");
}
