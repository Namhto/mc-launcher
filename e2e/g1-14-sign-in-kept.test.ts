import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Page } from "playwright-core";
import { expect, inject, test } from "vitest";
import { hasCredential, startApp } from "./app";
import { files, PLAYER_ID, restOfTheWay, standIn } from "./microsoft";
import { filledActions, TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-14 The sign-in survives a restart, until the player signs out", async () => {
  const microsoft = await standIn();
  const services = { MC_LAUNCHER_TEST_SERVICES: microsoft.address };
  const first = await startApp(inject("executable"), undefined, services);
  const { page, dataFolder } = first;
  const inFiles = async () =>
    (await Promise.all((await files(dataFolder)).map((file) => readFile(file, "utf8").catch(() => "")))).join("\n");

  const signIn = async (page: Page) => {
    microsoft.answers.push(
      [200, { device_code: "marked-device", user_code: "ABCD2345", verification_uri: "https://a.example", expires_in: 900 }],
      [200, { access_token: "marked-access", refresh_token: "marked-refresh", expires_in: 3600 }],
      ...restOfTheWay,
    );
    await page.getByRole("button", { name: "Use a code on another device" }).click();
    await page.getByText("MC Launcher keeps you signed in").waitFor();
  };

  await page.getByRole("link", { name: "Account Not signed in" }).click();
  await signIn(page);
  expect(await hasCredential(first, PLAYER_ID)).toBe(true);
  expect(await inFiles()).not.toContain("marked");
  await first.finish();
  expect(await hasCredential(first, PLAYER_ID)).toBe(true);

  // After the restart nobody is asked for anything, and the face is there as well.
  const asked = microsoft.paths.length;
  const second = await startApp(inject("executable"), dataFolder, services);
  const again = second.page;
  const account = again.getByRole("link", { name: "PixelMarten Microsoft account" });
  await account.waitFor();
  expect(await account.locator("rect").count()).toBe(64);
  expect(microsoft.paths.length).toBe(asked);

  // Sign out, with the keyboard, in the smallest window, where every control is inside.
  await again.setViewportSize({ width: 960, height: 600 });
  await again.getByRole("link", { name: "Settings" }).click();
  await again.getByText("Signed in as PixelMarten.").waitFor();
  expect(await filledActions(again)).toEqual([]);
  expect(await again.locator("main").innerText()).not.toMatch(TECHNICAL);
  const layout = await again.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - innerWidth,
    outside: [...document.querySelectorAll("a, button, select, summary")].filter(
      (control) => control.getBoundingClientRect().bottom > innerHeight,
    ).length,
  }));
  expect(layout).toEqual({ sideways: 0, outside: 0 });
  await again.getByRole("button", { name: "Sign out" }).press("Enter");
  await again.getByText("Nobody is signed in.").waitFor();
  await again.getByRole("link", { name: "Account Not signed in" }).waitFor();
  expect(await again.evaluate(() => (document.activeElement as HTMLElement).innerText)).toBe("Nobody is signed in.");
  expect(await hasCredential(second, PLAYER_ID)).toBe(false);
  expect(await inFiles()).not.toContain("PixelMarten");
  await second.finish();

  const third = await startApp(inject("executable"), dataFolder, services);
  await third.page.getByRole("link", { name: "Account Not signed in" }).click();
  await signIn(third.page);
  await third.finish();

  // With a damaged file the screen says so, and the next sign-in is kept as before.
  await writeFile(path.join(dataFolder, "accounts.json"), "{");
  const fourth = await startApp(inject("executable"), dataFolder, services);
  await fourth.page.getByRole("link", { name: "Account Not signed in" }).click();
  await fourth.page.getByText("The file accounts.json is damaged. Sign in again.").waitFor();
  await signIn(fourth.page);
  await fourth.finish();
  const fifth = await startApp(inject("executable"), dataFolder, services);
  await fifth.page.getByRole("link", { name: "PixelMarten Microsoft account" }).waitFor();
  await fifth.finish();
});
