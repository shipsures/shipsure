import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

export default defineConfig({
  resolve: {
    alias: {
      "@": fileURLToPath(new URL(".", import.meta.url)),
      // `server-only` throws outside React's server build; tests run in Node.
      "server-only": fileURLToPath(new URL("./test/server-only-stub.ts", import.meta.url)),
    },
  },
  test: {
    environment: "node",
    include: ["**/*.test.ts"],
    exclude: ["node_modules/**", ".next/**"],
    // AGENTS.md §6: 80% overall; 90% for the authorisation and security-header
    // code. Pages and layouts render in Playwright against staging, so unit
    // coverage counts the server-side modules.
    coverage: {
      provider: "v8",
      include: ["lib/**/*.ts", "proxy.ts", "next.config.ts", "instrumentation.ts"],
      exclude: ["**/*.test.ts"],
      reporter: ["text-summary", "text"],
      thresholds: {
        lines: 80,
        "lib/api.ts": { lines: 90 },
        "proxy.ts": { lines: 90 },
      },
    },
  },
});
