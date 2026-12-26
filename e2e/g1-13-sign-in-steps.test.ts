import { readFile } from "node:fs/promises";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { files, restOfTheWay, standIn, xboxLive } from "./microsoft";
import { TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-13 A sign-in that fails says at which step, and what to do", async () => {
  const microsoft = await standIn();
  const app = await startApp(inject("executable"), undefined, {
    MC_LAUNCHER_TEST_SERVICES: microsoft.address,
  });
  const { page } = app;
  const useCode = page.getByRole("button", { name: "Use a code on another device" });
  const steps = page.getByRole("listitem");
  const alert = page.getByRole("alert");
  /** Microsoft knows the player, by a code that is used at once. */
  const microsoftIsDone: [number, object][] = [
    [200, { device_code: "marked-device", user_code: "ABCD2345", verification_uri: "https://a.example", expires_in: 900 }],
    [200, { access_token: "marked-access", refresh_token: "marked-refresh", expires_in: 3600 }],
  ];
  await page.getByRole("link", { name: "Account Not signed in" }).click();

  // The player asks for the steps, with the keyboard.
  microsoft.answers.push(
    microsoftIsDone[0]!,
    [400, { error: "authorization_pending" }],
    microsoftIsDone[1]!,
    xboxLive,
    [401, { Identity: "0", XErr: 2148916238, Message: "marked", Redirect: "https://start.ui.xboxlive.com/x" }],
  );
  // Nothing in the left half moves up or down when the link for the code goes away.
  await page.setViewportSize({ width: 1280, height: 800 });
  const place = () => page.getByRole("button", { name: "Sign in with Microsoft" }).boundingBox();
  const before = await place();
  await useCode.click();
  await page.getByText("Step 1 of 4: Microsoft sign-in").waitFor();
  await useCode.waitFor({ state: "detached" });
  expect(await place()).toEqual(before);
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await steps.first().isVisible()).toBe(false);
  await page.locator("summary").press("Enter");
  await page.getByText("in progress").waitFor();
  expect(await steps.count()).toBe(4);

  // A child's account is stopped by Xbox Live.
  await alert.getByText("This account belongs to a child.").waitFor();
  await page.getByText("Step 2 of 4 did not work: Xbox Live").waitFor();
  expect(await steps.nth(0).innerText()).toContain("done");
  expect(await steps.nth(1).innerText()).toContain("did not work");
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);

  // The player closes the steps, and the next failure opens them again.
  await page.getByText("What is MC Launcher doing?").click();
  await steps.first().waitFor({ state: "hidden" });
  microsoft.answers.push(...microsoftIsDone, ...restOfTheWay.slice(0, 2), [
    403,
    { path: "/marked", errorMessage: "Invalid app registration, see https://aka.ms/AppRegInfo for more information" },
  ]);
  await useCode.click();
  await alert.getByText("Mojang has not approved MC Launcher").waitFor();
  await page.getByText("Step 3 of 4 did not work: Minecraft licence").waitFor();
  expect(await steps.nth(2).isVisible()).toBe(true);

  // An account without the game, and one that has no player name yet.
  microsoft.answers.push(...microsoftIsDone, ...restOfTheWay.slice(0, 3), [200, { items: [], keyId: "1" }]);
  await useCode.click();
  await alert.getByText("This Microsoft account does not own Minecraft: Java Edition").waitFor();
  await page.getByText("Step 3 of 4 did not work: Minecraft licence").waitFor();
  microsoft.answers.push(...microsoftIsDone, ...restOfTheWay.slice(0, 4), [404, { error: "NOT_FOUND" }]);
  await useCode.click();
  await alert.getByText("Create it on minecraft.net").waitFor();
  await page.getByText("Step 4 of 4 did not work: Profile and skin").waitFor();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
  // Neither is signed in.
  await page.getByRole("link", { name: "Not now" }).click();
  await page.getByRole("link", { name: "Account Not signed in" }).waitFor();

  // Nothing of it is in a file of the launcher, although the log says what went wrong.
  const texts = await Promise.all((await files(app.dataFolder)).map((file) => readFile(file, "utf8").catch(() => "")));
  expect(texts.join("\n")).toContain("2148916238");
  expect(texts.join("\n")).not.toContain("marked");
  await app.finish();
});
