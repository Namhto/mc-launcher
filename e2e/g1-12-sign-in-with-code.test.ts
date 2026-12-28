import { readFile } from "node:fs/promises";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { brokenSkin, files, pathsOfTheRest, restOfTheWay, standIn } from "./microsoft";
import { filledActions, frameProblems, isInView, TECHNICAL, WIDTHS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-12 The sign-in goes on with a code on another device", async () => {
  const microsoft = await standIn();
  const app = await startApp(inject("executable"), undefined, {
    MC_LAUNCHER_TEST_SERVICES: microsoft.address,
  });
  const { page } = app;
  const useCode = page.getByRole("button", { name: "Use a code on another device" });
  const alert = page.getByRole("alert");
  const givesCode = (code: string): [number, object] => [
    200,
    {
      device_code: "marked-device",
      user_code: code,
      verification_uri: "https://www.microsoft.com/link",
      expires_in: 900,
      interval: 1,
    },
  ];
  const says = (error: string): [number, object] => [400, { error }];

  // The browser does not come back, and the code takes its place.
  await page.getByRole("link", { name: "Account Not signed in" }).click();
  await page.setViewportSize({ width: 960, height: 600 });
  await page.getByRole("button", { name: "Sign in with Microsoft" }).click();
  await page.getByText("Waiting for your browser").waitFor();
  await expect.poll(() => readFile(app.browserFile, "utf8").catch(() => "")).toContain("/authorize");
  const opened = await readFile(app.browserFile, "utf8");
  microsoft.answers.push(givesCode("FIRST234"), says("authorization_pending"), says("authorization_declined"));
  await useCode.press("Enter");
  await page.getByText("FIRST234").waitFor();
  await page.getByText("www.microsoft.com/link", { exact: true }).waitFor();
  // Nobody waits for the browser any more, and a sign-in is under way already.
  await expect(fetch(new URL(opened.trim()).searchParams.get("redirect_uri")!)).rejects.toThrow();
  expect(await filledActions(page)).toEqual([]);
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  expect(await frameProblems(page, { width: WIDTHS.form })).toEqual([]);
  expect(await isInView(page, "Copy the code")).toBe(true);

  // The player says no there.
  await page.getByText("cancelled on Microsoft's page").waitFor();
  expect(await page.getByText("FIRST234").count()).toBe(0);
  expect(await alert.innerText()).toBe("");

  // The code gets too old.
  microsoft.answers.push(givesCode("SECOND23"), says("expired_token"));
  await useCode.click();
  await alert.getByText("The code was not used in time").waitFor();

  // It works, after the launcher asked once too early.
  const before = microsoft.forms.length;
  microsoft.answers.push(givesCode("THIRD234"), says("authorization_pending"), [
    200,
    { access_token: "marked-access", refresh_token: "marked-refresh", expires_in: 3600 },
  ]);
  microsoft.answers.push(...restOfTheWay.slice(0, -1), brokenSkin);
  await useCode.click();
  await page.getByText("THIRD234").waitFor();
  await page.getByRole("heading", { level: 1, name: "Welcome, PixelMarten" }).waitFor();
  expect(await alert.innerText()).toBe("");
  expect(microsoft.paths.slice(before)).toEqual(["/devicecode", "/token", "/token", ...pathsOfTheRest]);
  expect(microsoft.forms[before + 2]!.get("device_code")).toBe("marked-device");
  await page.getByRole("button", { name: "Go to your instances" }).click();
  // A picture that nobody can read costs the face and not the sign-in.
  const account = page.getByRole("link", { name: "PixelMarten Microsoft account" });
  await account.waitFor();
  expect(await account.locator("rect").count()).toBe(0);

  // A code opens no page, and nothing of it is in a file of the launcher.
  expect(await readFile(app.browserFile, "utf8")).toBe(opened);
  for (const file of await files(app.dataFolder)) {
    const text = await readFile(file, "utf8").catch(() => "");
    for (const secret of ["marked-", "FIRST234", "SECOND23", "THIRD234"]) {
      expect(text.includes(secret), file).toBe(false);
    }
  }
  await app.finish();
});
