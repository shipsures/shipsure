// M1.2 acceptance, in Swedish, against a deployed environment:
// - an invited tester signs in, creates a workspace and invites a second
//   tester;
// - the second tester cannot see the workspace until they accept;
// - after accepting, they are a member with the invited role;
// - the first tester creates a project from the stack recommendation;
// - nobody can sign up on their own.
// M1.6 acceptance (second test): a static React and a Next.js project each
// start a sandbox whose preview loads on its own address; the preview
// cannot use the builder's cookie; an altered link and a browser without
// the preview cookie are refused. Test projects are named "E2E …" so the
// deploy deletes their repositories afterwards (decision 0041 §6).
// M1.7 acceptance (third test): the builder in Swedish shows the template
// app in its preview frame; chat works and a key in chat is refused and not
// stored; a seeded checkpoint is undone and the preview shows the earlier
// state; the builder pages pass an accessibility check (axe).
// The deploy workflow creates both testers (scripts/e2e-user.sh), as an
// admin would invite them, and checks that the pool allows no self sign-up.
import { execFileSync } from "node:child_process";

import AxeBuilder from "@axe-core/playwright";
import { type Page, expect, test } from "@playwright/test";

import { required, signInAtCognito } from "./helpers";

test.use({ locale: "sv-SE" });

async function signIn(page: Page, email: string, password: string) {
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

async function signOut(page: Page) {
  await page.goto("/");
  await page.getByRole("button", { name: "Logga ut" }).click();
  await page.waitForURL((url) => url.pathname === "/");
  await expect(page.getByText("Du är inte inloggad.")).toBeVisible();
}

test("a tester creates a workspace and invites a second tester, in Swedish", async ({ page }) => {
  const first = { email: required("E2E_EMAIL"), password: required("E2E_PASSWORD") };
  const second = { email: required("E2E_EMAIL_2"), password: required("E2E_PASSWORD_2") };
  const name = `Testbyrån ${Date.now()}`;

  // The first tester creates a workspace.
  await signIn(page, first.email, first.password);
  await expect(page.getByRole("heading", { name: "Dina arbetsytor" })).toBeVisible();
  await expect(page.getByText("Du har inga arbetsytor än.")).toBeVisible();
  await page.getByLabel("Namn på arbetsytan").fill(name);
  await page.getByRole("button", { name: "Skapa arbetsyta" }).click();
  await page.waitForURL(/\/workspaces\/ws_[0-9a-z]{26}$/);
  const workspaceUrl = page.url();
  await expect(page.getByRole("heading", { name })).toBeVisible();
  await expect(page.getByText("Din roll: Ägare")).toBeVisible();

  // …creates a project from the recommendation (M1.4): an app for
  // signed-in users, so the simpler kind is recommended…
  const newProject = page.getByRole("region", { name: "Nytt projekt" });
  await newProject.getByLabel("Namn på projektet").fill("E2E Bokningar");
  await newProject.getByRole("radio", { name: "Nej" }).check();
  await newProject.getByRole("button", { name: "Visa rekommendation" }).click();
  await expect(
    newProject.getByText("Vi rekommenderar: Webbapp för inloggade användare"),
  ).toBeVisible();
  await expect(
    newProject.getByText("Alternativ: Webbapp med sidor som visas direkt för alla"),
  ).toBeVisible();
  await newProject.getByRole("button", { name: "Använd rekommendationen" }).click();
  await expect(
    page
      .getByRole("region", { name: "Projekt", exact: true })
      .getByText("E2E Bokningar (för inloggade användare)"),
  ).toBeVisible();

  // …and invites the second as an editor.
  const inviteSection = page.getByRole("region", { name: "Bjud in någon" });
  await inviteSection.getByLabel("E-postadress").fill(second.email);
  await inviteSection.getByLabel("Roll").selectOption("editor");
  await inviteSection.getByRole("button", { name: "Bjud in" }).click();
  await expect(inviteSection.getByRole("status")).toContainText(second.email);
  const link = await inviteSection.getByLabel("Inbjudan till en arbetsyta").inputValue();
  expect(link).toMatch(/\/invite#[A-Za-z0-9_-]{43}$/);
  await signOut(page);

  // The second tester sees nothing of the workspace before accepting.
  await signIn(page, second.email, second.password);
  await expect(page.getByText("Du har inga arbetsytor än.")).toBeVisible();
  await page.goto(workspaceUrl);
  await expect(page.getByText("Du har inte åtkomst till den här arbetsytan.")).toBeVisible();

  // Accepting the link makes them an editor.
  await page.goto(link);
  await expect(page, "the token leaves the address bar").toHaveURL(/\/invite$/);
  await page.getByRole("button", { name: "Gå med i arbetsytan" }).click();
  await page.waitForURL(workspaceUrl);
  await expect(page.getByText("Din roll: Redigerare")).toBeVisible();
  const members = page.getByRole("region", { name: "Medlemmar" });
  await expect(members.getByText(`${first.email} — Ägare`)).toBeVisible();
  await expect(members.getByText(`${second.email} — Redigerare`)).toBeVisible();
  // An editor gets no owner controls.
  await expect(page.getByRole("region", { name: "Bjud in någon" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Ta bort" })).toHaveCount(0);

  // The same link does not work twice.
  await page.goto(link);
  await page.getByRole("button", { name: "Gå med i arbetsytan" }).click();
  // Next.js adds an empty route-announcer alert to every page; match by text.
  await expect(page.getByText("Inbjudan fungerar inte längre. Be om en ny.")).toBeVisible();
  await signOut(page);
});

const PUBLIC_PAGES =
  "Ska personer som inte är inloggade kunna se sidor i appen, till exempel en butik, en meny eller en informationssida?";
const FOUND_ON_GOOGLE =
  "Är det viktigt att de sidorna hittas på Google, ser bra ut när de delas som länk och laddas snabbt för nya besökare?";

async function createProject(page: Page, name: string, server: boolean) {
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

async function previewProject(page: Page, name: string, builderOrigin: string) {
  const row = page.getByRole("group", { name: `Starta förhandsvisning: ${name}` });
  // The project's repository is created in the background; until it is
  // ready (or while the previous sandbox is still stopping) a start is
  // refused, so try again.
  await expect(async () => {
    await row.getByRole("button", { name: "Starta förhandsvisning" }).click();
    await expect(row.getByText("Förhandsvisningen startar.")).toBeVisible({ timeout: 5_000 });
  }).toPass({ timeout: 300_000, intervals: [10_000] });
  await expect(row.getByText("Förhandsvisningen är igång.")).toBeVisible({ timeout: 15 * 60_000 });

  let enterUrl = "";
  const remember = (request: { url(): string }) => {
    if (request.url().includes("/_shipsure/enter?token=")) enterUrl = request.url();
  };
  page.context().on("request", remember);
  const opened = page.context().waitForEvent("page");
  await row.getByRole("button", { name: "Öppna förhandsvisningen" }).click();
  const preview = await opened;
  // The proxy's own page reloads itself until the development server answers.
  await expect(preview).toHaveTitle("App", { timeout: 5 * 60_000 });
  page.context().off("request", remember);
  const previewOrigin = new URL(preview.url()).origin;
  expect(previewOrigin, "the preview has its own address").not.toBe(builderOrigin);
  expect(enterUrl).not.toBe("");

  // The preview cannot send the builder's cookie: a request from the
  // preview to the builder carries none, while the builder's own does.
  // The template's own CSP (connect-src 'self') already stops the request
  // in the browser, but an app may change its CSP, so the check runs in a
  // copy of this browser's state with CSP bypassed: it tests the cookie
  // scoping alone.
  const checker = await page
    .context()
    .browser()!
    .newContext({ bypassCSP: true, storageState: await page.context().storageState() });
  const cookies: string[] = [];
  await checker.route(`${builderOrigin}/v1/me`, async (route) => {
    cookies.push((await route.request().allHeaders())["cookie"] ?? "");
    await route.continue();
  });
  const probe = (url: string) =>
    fetch(url, { credentials: "include", mode: "no-cors" }).then(
      () => undefined,
      () => undefined,
    );
  const ownPage = await checker.newPage();
  await ownPage.goto(page.url());
  await ownPage.evaluate(probe, `${builderOrigin}/v1/me`);
  await expect.poll(() => cookies.length).toBe(1);
  const previewPage = await checker.newPage();
  await previewPage.goto(enterUrl);
  await expect(previewPage).toHaveTitle("App", { timeout: 60_000 });
  await previewPage.evaluate(probe, `${builderOrigin}/v1/me`);
  await expect.poll(() => cookies.length).toBe(2);
  expect(cookies[0], "the builder's own request is signed in").toContain(
    "__Host-shipsure_session=",
  );
  expect(cookies[1], "the preview's request carries no builder cookie").not.toContain(
    "__Host-shipsure_session",
  );
  await checker.close();

  // An altered link is refused, and so is a browser without the preview
  // cookie.
  const stranger = await page.context().browser()!.newContext();
  const other = await stranger.newPage();
  const altered = enterUrl.replace(/.$/, (c) => (c === "A" ? "B" : "A"));
  await other.goto(altered);
  await expect(other.getByText("Öppna förhandsvisningen från byggaren igen.")).toBeVisible();
  await other.goto(`${previewOrigin}/`);
  await expect(other.getByText("Öppna förhandsvisningen från byggaren igen.")).toBeVisible();
  await stranger.close();
  await preview.close();

  await row.getByRole("button", { name: "Stoppa förhandsvisningen" }).click();
  await expect(row.getByText("Förhandsvisningen är stoppad.")).toBeVisible();
}

test("a tester previews a static and a server project, in Swedish", async ({ page }) => {
  test.setTimeout(45 * 60_000);
  const first = { email: required("E2E_EMAIL"), password: required("E2E_PASSWORD") };
  await signIn(page, first.email, first.password);
  await page.getByLabel("Namn på arbetsytan").fill(`Förhandsvisning ${Date.now()}`);
  await page.getByRole("button", { name: "Skapa arbetsyta" }).click();
  await page.waitForURL(/\/workspaces\/ws_[0-9a-z]{26}$/);
  const builderOrigin = new URL(page.url()).origin;
  await createProject(page, "E2E Butik", false);
  await createProject(page, "E2E Nyheter", true);
  await previewProject(page, "E2E Butik", builderOrigin);
  await previewProject(page, "E2E Nyheter", builderOrigin);
  await signOut(page);
});

/** WCAG 2.2 AA violations on the page, outside the previewed app. */
async function accessibilityViolations(page: Page) {
  const result = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .exclude("iframe")
    .analyze();
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(", ")}`);
}

/** The title of the page in the builder's preview frame ("" until loaded). */
async function previewTitle(page: Page): Promise<string> {
  const handle = await page.locator('iframe[title="Förhandsvisning av appen"]').elementHandle();
  const frame = await handle?.contentFrame();
  return frame ? await frame.title().catch(() => "") : "";
}

/** The text of the page in the builder's preview frame ("" until loaded). */
async function previewText(page: Page): Promise<string> {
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
async function expectPreviewTitle(page: Page, title: string, timeout = 5 * 60_000) {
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

test("a tester builds in Swedish: preview, undo, a refused key and a feature through chat", async ({
  page,
}) => {
  test.setTimeout(60 * 60_000);
  const seed = required("E2E_SEED_SCRIPT");
  const outputs = required("E2E_OUTPUTS");
  await signIn(page, required("E2E_EMAIL"), required("E2E_PASSWORD"));
  await page.getByLabel("Namn på arbetsytan").fill(`Byggaren ${Date.now()}`);
  await page.getByRole("button", { name: "Skapa arbetsyta" }).click();
  await page.waitForURL(/\/workspaces\/ws_[0-9a-z]{26}$/);
  const workspace = new URL(page.url()).pathname.split("/").at(-1) ?? "";
  await createProject(page, "E2E Byggare", false);
  expect(await accessibilityViolations(page), "workspace page").toEqual([]);

  const row = page.getByRole("group", { name: "Starta förhandsvisning: E2E Byggare" });
  await expect(async () => {
    await row.getByRole("button", { name: "Starta förhandsvisning" }).click();
    await expect(row.getByText("Förhandsvisningen startar.")).toBeVisible({ timeout: 5_000 });
  }).toPass({ timeout: 300_000, intervals: [10_000] });
  await row.getByRole("link", { name: "Öppna byggaren" }).click();
  await page.waitForURL(/\/sessions\/ses_[0-9a-z]{26}$/);
  const session = new URL(page.url()).pathname.split("/").at(-1) ?? "";
  await expect(page.getByRole("heading", { name: "Byggaren: E2E Byggare" })).toBeVisible();
  await expect(page.getByText("Under testperioden är appens kod offentlig.")).toBeVisible();

  // The template app appears in the preview frame.
  await expect(page.getByRole("status")).toContainText("Appen är igång.", {
    timeout: 15 * 60_000,
  });
  await expectPreviewTitle(page, "App");
  expect(await accessibilityViolations(page), "builder page").toEqual([]);

  // A key in chat is refused and not stored, so it never reaches the agent
  // (built from parts so that secret scanners do not flag this file).
  const log = page.getByRole("log");
  const key = ["gh", "p_", "Zq9xV2mK7pL4nR8sT1wY3bC6dF0gH5jA2eUk"].join("");
  await page.getByLabel("Meddelande").fill(`Här är min nyckel: ${key}`);
  await page.getByRole("button", { name: "Skicka" }).click();
  await expect(
    page.getByText("ser ut att innehålla en nyckel eller ett lösenord och sparades inte"),
  ).toBeVisible();
  await expect(log).not.toContainText(key);
  await page.reload();
  await expect(page.getByRole("log")).toContainText("Inga meddelanden än.");
  await expect(page.getByRole("log")).not.toContainText(key);

  // A seeded checkpoint changes the page title; the preview shows it.
  execFileSync("bash", [seed, outputs, workspace, session], {
    stdio: "inherit",
    timeout: 10 * 60_000,
  });
  const history = page.getByRole("list", { name: "Ändringar" });
  await expect(history).toContainText("Ändrade sidans titel", { timeout: 60_000 });
  await expect(page.getByRole("status")).toContainText("Senaste ändring: Ändrade sidans titel");
  await expectPreviewTitle(page, "App (ändrad)");

  // Undo: a new checkpoint, and the preview shows the earlier state.
  await page.getByRole("button", { name: "Ångra: Ändrade sidans titel" }).click();
  await expect(history).toContainText("Ångrade: Ändrade sidans titel", { timeout: 3 * 60_000 });
  await expectPreviewTitle(page, "App");
  await expect(history).toContainText("Ändrade sidans titel");

  // M1.8: the tester asks for a change in plain Swedish. The agent changes
  // the app through the model proxy, saves a checkpoint after the tests
  // pass, answers, and the preview shows the change.
  await page
    .getByLabel("Meddelande")
    .fill("Byt sidans titel till Butik Bergström. Ändra inget annat.");
  await page.getByRole("button", { name: "Skicka" }).click();
  await expect(page.getByRole("log")).toContainText("Du: Byt sidans titel till Butik Bergström");
  await expect(page.getByRole("log")).toContainText("Assistenten:", { timeout: 20 * 60_000 });
  await expect(history.getByRole("listitem")).toHaveCount(3, { timeout: 5 * 60_000 });
  await expectPreviewTitle(page, "Butik Bergström", 10 * 60_000);
  expect(await accessibilityViolations(page), "builder page after the agent's change").toEqual([]);

  await page.getByRole("button", { name: "Stoppa förhandsvisningen" }).click();
  await expect(page.getByRole("status")).toContainText("Byggaren är stoppad.", {
    timeout: 60_000,
  });
  await signOut(page);
});
