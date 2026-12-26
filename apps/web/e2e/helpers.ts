// Shared steps for the browser tests against a deployed environment.
import { type Page, expect } from "@playwright/test";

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

export async function signIn(page: Page, email: string, password: string) {
  await page.goto("/");
  await expect(page.getByText("Du är inte inloggad.")).toBeVisible();
  await page.getByRole("link", { name: "Logga in" }).click();
  await expect(
    page.getByRole("link", { name: /sign up|create.*account|registrera|skapa konto/i }),
    "no way to sign up",
  ).toHaveCount(0);
  await signInAtCognito(page, email, password);
  await page.waitForURL((url) => url.pathname === "/");
}

export async function signOut(page: Page) {
  await page.goto("/");
  await page.getByRole("button", { name: "Logga ut" }).click();
  await page.waitForURL((url) => url.pathname === "/");
  await expect(page.getByText("Du är inte inloggad.")).toBeVisible();
}

export const PUBLIC_PAGES =
  "Ska personer som inte är inloggade kunna se sidor i appen, till exempel en butik, en meny eller en informationssida?";
export const FOUND_ON_GOOGLE =
  "Är det viktigt att de sidorna hittas på Google, ser bra ut när de delas som länk och laddas snabbt för nya besökare?";

export async function createProject(page: Page, name: string, server: boolean) {
  const newProject = page.getByRole("region", { name: "Nytt projekt" });
  await newProject.getByLabel("Namn på projektet").fill(name);
  if (server) {
    await newProject
      .getByRole("group", { name: PUBLIC_PAGES })
      .getByRole("radio", { name: "Ja" })
      .check();
    await newProject
      .getByRole("group", { name: FOUND_ON_GOOGLE })
      .getByRole("radio", { name: "Ja" })
      .check();
  } else {
    await newProject
      .getByRole("group", { name: PUBLIC_PAGES })
      .getByRole("radio", { name: "Nej" })
      .check();
  }
  await newProject.getByRole("button", { name: "Visa rekommendation" }).click();
  await newProject.getByRole("button", { name: "Använd rekommendationen" }).click();
  const kind = server ? "med sidor som visas direkt för alla" : "för inloggade användare";
  await expect(
    page.getByRole("region", { name: "Projekt", exact: true }).getByText(`${name} (${kind})`),
  ).toBeVisible();
}

/** The title of the page in the builder's preview frame ("" until loaded). */
export async function previewTitle(page: Page): Promise<string> {
  const handle = await page.locator('iframe[title="Förhandsvisning av appen"]').elementHandle();
  const frame = await handle?.contentFrame();
  return frame ? await frame.title().catch(() => "") : "";
}

/** The text of the page in the builder's preview frame ("" until loaded). */
export async function previewText(page: Page): Promise<string> {
  const handle = await page.locator('iframe[title="Förhandsvisning av appen"]').elementHandle();
  const frame = await handle?.contentFrame();
  return frame
    ? await frame
        .locator("body")
        .innerText()
        .catch(() => "")
    : "";
}

/**
 * Reload the preview until its title is `title`. On failure the message
 * says what the frame showed and how the preview answered (status and path
 * only: an entry link's query carries a token).
 */
export async function expectPreviewTitle(page: Page, title: string, timeout = 5 * 60_000) {
  const answers: string[] = [];
  const record = (response: {
    url(): string;
    status(): number;
    request(): { isNavigationRequest(): boolean };
  }) => {
    if (response.request().isNavigationRequest()) {
      answers.push(`${response.status()} ${new URL(response.url()).pathname}`);
    }
  };
  page.on("response", record);
  try {
    await expect(async () => {
      if ((await previewTitle(page)) !== title) {
        await page.getByRole("button", { name: "Ladda om förhandsvisningen" }).click();
        await page.waitForTimeout(3_000);
      }
      const seen = await previewTitle(page);
      const detail =
        seen === title
          ? ""
          : `frame text: ${JSON.stringify(await previewText(page))}; answers: ${answers.slice(-8).join(", ")}`;
      expect(seen, detail).toBe(title);
    }).toPass({ timeout, intervals: [5_000] });
  } finally {
    page.off("response", record);
  }
}
