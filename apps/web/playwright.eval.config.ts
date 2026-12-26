// The evaluation suite (decision 0047), run by the deploy workflow's `eval`
// job against a deployed environment:
//   E2E_BASE_URL=… E2E_EMAIL=… E2E_PASSWORD=… EVAL_MODEL=… EVAL_RUN=… \
//     EVAL_OUT=results.json pnpm --filter @shipsure/web eval
// Traces, screenshots and videos stay off, as in the browser tests: they
// would hold the test user's password and session cookie.
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "./e2e/eval",
  testMatch: "**/*.eval.ts",
  timeout: 330 * 60_000,
  retries: 0,
  workers: 1,
  reporter: [["list"]],
  use: {
    baseURL: process.env.E2E_BASE_URL,
    locale: "sv-SE",
    trace: "off",
    screenshot: "off",
    video: "off",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
});
