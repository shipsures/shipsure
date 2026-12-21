// M1.2 acceptance, in Swedish, against a deployed environment:
// - an invited tester signs in, creates a workspace and invites a second
//   tester;
// - the second tester cannot see the workspace until they accept;
// - after accepting, they are a member with the invited role;
// - the first tester creates a project from the stack recommendation;
// - nobody can sign up on their own.
// The deploy workflow creates both testers (scripts/e2e-user.sh), as an
// admin would invite them, and checks that the pool allows no self sign-up.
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
  await newProject.getByLabel("Namn på projektet").fill("Bokningar");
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
      .getByText("Bokningar (för inloggade användare)"),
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
