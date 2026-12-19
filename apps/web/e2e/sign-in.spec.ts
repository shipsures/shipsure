// Sign-in through Cognito's managed login and back, against a deployed
// environment. Proves the browser holds only the HttpOnly session cookie:
// no token in page scripts' reach (docs/BRIEF.md §5 AuthN, decision 0027).
import { type Page, expect, test } from "@playwright/test";

const SESSION_COOKIE = "__Host-shipsure_session";
// A JWT: three base64url parts, the first starting with `{"` encoded.
const TOKEN_LIKE = /eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]*/;

function required(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set`);
  return value;
}

async function signInAtCognito(page: Page, email: string, password: string) {
  await page.waitForURL(/amazoncognito\.com/);
  await page.getByRole("textbox", { name: /email/i }).fill(email);
  const passwordBox = page.getByLabel(/^password/i);
  // Managed login may ask for the email first and the password next.
  if (!(await passwordBox.isVisible())) {
    await page.getByRole("button", { name: /^(next|continue)$/i }).click();
  }
  await passwordBox.fill(password);
  await passwordBox.press("Enter");
}

test("sign in and out; no token ever reaches page scripts", async ({ page, context, baseURL }) => {
  const origin = new URL(required("E2E_BASE_URL")).origin;
  const email = required("E2E_EMAIL");
  const password = required("E2E_PASSWORD");

  // Every same-origin response body a page script could read.
  const leaks: string[] = [];
  page.on("response", async (response) => {
    const url = new URL(response.url());
    if (url.origin !== origin || response.status() >= 300) return;
    const body = await response.text().catch(() => "");
    if (TOKEN_LIKE.test(body)) leaks.push(url.pathname);
  });

  await page.goto("/");
  await expect(page.getByText("You are not signed in.")).toBeVisible();
  await page.getByRole("link", { name: "Sign in" }).click();
  await signInAtCognito(page, email, password);

  await page.waitForURL(`${baseURL}/`);
  await expect(page.getByText(/^Signed in as /)).toBeVisible();
  expect(page.url(), "no code or token left in the address").not.toMatch(
    /[?#&](code|token|id_token|access_token)=/,
  );

  const cookies = await context.cookies(origin);
  const session = cookies.find((c) => c.name === SESSION_COOKIE);
  expect(session, "session cookie set").toBeDefined();
  expect(session?.httpOnly).toBe(true);
  expect(session?.secure).toBe(true);
  expect(session?.sameSite).toBe("Lax");
  expect(cookies.map((c) => c.name).sort(), "only the session cookie on our origin").toEqual([
    SESSION_COOKIE,
  ]);

  const visibleToScripts = await page.evaluate(() => ({
    cookie: document.cookie,
    local: JSON.stringify({ ...localStorage }),
    session: JSON.stringify({ ...sessionStorage }),
    html: document.documentElement.outerHTML,
  }));
  expect(visibleToScripts.cookie).not.toContain(SESSION_COOKIE);
  for (const [where, text] of Object.entries(visibleToScripts)) {
    expect(TOKEN_LIKE.test(text), `no token in ${where}`).toBe(false);
  }
  expect(leaks, "no token in any response a script could read").toEqual([]);

  await page.getByRole("button", { name: "Sign out" }).click();
  await page.waitForURL(`${baseURL}/`);
  await expect(page.getByText("You are not signed in.")).toBeVisible();
  const after = await context.cookies(origin);
  expect(
    after.find((c) => c.name === SESSION_COOKIE),
    "session cookie cleared",
  ).toBeUndefined();
});
