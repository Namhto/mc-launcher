import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { files, pathsOfTheRest, PLAYER_ID, restOfTheWay, standIn } from "./microsoft";
import { filledActions, frameProblems, isInView, TECHNICAL, WIDTHS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-11 The sign-in goes to the browser and back", async () => {
  const microsoft = await standIn();
  const app = await startApp(inject("executable"), undefined, {
    MC_LAUNCHER_TEST_SERVICES: microsoft.address,
  });
  const { page } = app;
  const opened = async () => {
    const lines = (await readFile(app.browserFile, "utf8").catch(() => "")).trim().split("\n");
    return lines.filter(Boolean).map((line) => new URL(line));
  };
  /** The page that was opened as the last of so many. */
  const pageOf = async (count: number) => {
    await expect.poll(async () => (await opened()).length).toBe(count);
    return (await opened())[count - 1]!;
  };
  /** Microsoft sends the browser back to the launcher with these values. */
  const comeBack = async (from: URL, values: Record<string, string>) => {
    const back = new URL(from.searchParams.get("redirect_uri")!);
    back.search = String(new URLSearchParams({ ...values, state: from.searchParams.get("state")! }));
    return (await fetch(back)).text();
  };
  const signIn = page.getByRole("button", { name: "Sign in with Microsoft" });
  const alert = page.getByRole("alert");

  await page.getByRole("link", { name: "Account Not signed in" }).click();
  await signIn.waitFor();
  expect(await filledActions(page)).toEqual(["Sign in with Microsoft"]);
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await frameProblems(page, { width: WIDTHS.form })).toEqual([]);

  // Whoever looks at another screen meanwhile finds it going on.
  await signIn.click();
  await page.getByText("Waiting for your browser").waitFor();
  await page.getByRole("link", { name: "Instances" }).click();
  await page.getByRole("link", { name: "Account Signing in" }).click();
  await page.getByText("Waiting for your browser").waitFor();
  expect(await frameProblems(page, { width: WIDTHS.form })).toEqual([]);
  expect(await isInView(page, "Open the page again")).toBe(true);

  // Cancel, with the keyboard.
  const first = await pageOf(1);
  expect(first.origin + first.pathname).toBe(`${microsoft.address}/authorize`);
  expect(first.searchParams.get("scope")).toBe("XboxLive.signin offline_access");
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  await page.getByRole("button", { name: "Cancel" }).press("Enter");
  await page.getByText("The sign-in was cancelled.").waitFor();
  expect(await alert.innerText()).toBe("");
  // The port that the browser would come back to is closed.
  await expect(comeBack(first, { code: "too-late" })).rejects.toThrow();
  expect(await page.evaluate(() => (document.activeElement as HTMLElement).innerText)).toBe("Sign in with Microsoft");

  // The player says no on Microsoft's page, after opening it once more.
  // A second press right after the first one opens no second page.
  await new Promise((done) => setTimeout(done, 600));
  await page.keyboard.press("Enter");
  await page.getByText("Waiting for your browser").waitFor();
  await page.keyboard.press("Enter");
  const second = await pageOf(2);
  await page.getByRole("button", { name: "Open the page again" }).click();
  expect((await pageOf(3)).href).toBe(second.href);
  // Whoever does not know the state changes nothing.
  const forged = new URL(second.searchParams.get("redirect_uri")!);
  forged.search = "code=forged&state=wrong";
  expect((await fetch(forged)).status).toBe(404);
  await page.getByText("Waiting for your browser").waitFor();
  expect(await comeBack(second, { error: "access_denied" })).toContain("The sign-in was not finished");
  await page.getByText("cancelled on Microsoft's page").waitFor();
  expect(await alert.innerText()).toBe("");

  // Microsoft refuses the code.
  microsoft.answers.push([400, { error: "invalid_grant" }]);
  await signIn.click();
  await comeBack(await pageOf(4), { code: "marked-code" });
  await expect.poll(() => alert.innerText()).toMatch(/^Microsoft could not finish the sign-in\./);

  // It works.
  const before = microsoft.forms.length;
  microsoft.answers.push(
    [200, { access_token: "marked-access", refresh_token: "marked-refresh", expires_in: 3600 }],
    ...restOfTheWay,
  );
  await signIn.click();
  const last = await pageOf(5);
  expect(await comeBack(last, { code: "marked-code" })).toContain("You can close this tab");
  await page.getByRole("heading", { level: 1, name: "Welcome, PixelMarten" }).waitFor();
  expect(await isInView(page, "Go to your instances")).toBe(true);
  expect(await filledActions(page)).toEqual(["Go to your instances"]);
  expect(await alert.innerText()).toBe("");
  expect(microsoft.paths.slice(before)).toEqual(["/token", ...pathsOfTheRest]);
  const sent = microsoft.forms[before]!;
  expect(sent.get("code")).toBe("marked-code");
  expect(createHash("sha256").update(sent.get("code_verifier")!).digest("base64url")).toBe(
    last.searchParams.get("code_challenge"),
  );
  await page.getByRole("button", { name: "Go to your instances" }).click();
  const account = page.getByRole("link", { name: "PixelMarten Microsoft account" });
  await account.waitFor();
  // The head of the skin, as the page draws it.
  const pixels = account.locator("rect");
  expect(await pixels.count()).toBe(64);
  expect(await pixels.first().evaluate((pixel) => getComputedStyle(pixel).fill)).toBe("rgb(119, 119, 119)");
  expect(await page.locator("body").innerText()).not.toContain(PLAYER_ID);

  // Nothing of it is in a file of the launcher.
  for (const file of await files(app.dataFolder)) {
    const text = await readFile(file, "utf8").catch(() => "");
    for (const secret of ["marked-", sent.get("code_verifier")!, last.searchParams.get("state")!]) {
      expect(text.includes(secret), file).toBe(false);
    }
  }
  await app.finish();
});
