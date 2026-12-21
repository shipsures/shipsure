// Shared steps for the browser tests against a deployed environment.
import type { Page } from "@playwright/test";

export function required(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set`);
  return value;
}

/** Fill Cognito's managed login, in English or Swedish. */
export async function signInAtCognito(page: Page, email: string, password: string) {
  await page.waitForURL(/amazoncognito\.com/);
  await page.getByRole("textbox", { name: /e-?post|email/i }).fill(email);
  const passwordBox = page.getByLabel(/^(password|lösenord)/i);
  // Managed login may ask for the email first and the password next.
  if (!(await passwordBox.isVisible())) {
    await page.getByRole("button", { name: /^(next|continue|nästa|fortsätt)$/i }).click();
  }
  await passwordBox.fill(password);
  await passwordBox.press("Enter");
}
