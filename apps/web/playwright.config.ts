// End-to-end tests against a deployed environment (docs/BRIEF.md §6:
// Playwright E2E against staging). Run by the deploy workflow:
//   E2E_BASE_URL=https://<id>.cloudfront.net E2E_EMAIL=... E2E_PASSWORD=... \
//     pnpm --filter @shipsure/web e2e
// Traces, screenshots and videos stay off: they would hold the test user's
// password and session cookie, and workflow artifacts are public.
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "./e2e",
  testMatch: "**/*.spec.ts",
  timeout: 90_000,
  retries: 0,
  workers: 1,
  reporter: [["list"]],
  use: {
    baseURL: process.env.E2E_BASE_URL,
    locale: "en-GB",
    trace: "off",
    screenshot: "off",
    video: "off",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
});
