import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { hasCredential, startApp } from "./app";
import { files, PLAYER_ID, renewed, restOfTheWay, signInWithCode, standIn } from "./microsoft";
import { filledActions, TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-14 The sign-in survives a restart, until the player signs out", async () => {
  const microsoft = await standIn();
  const services = { MC_LAUNCHER_TEST_SERVICES: microsoft.address };
  const first = await startApp(inject("executable"), undefined, services);
  const { page, dataFolder } = first;
  const inFiles = async () =>
    (await Promise.all((await files(dataFolder)).map((file) => readFile(file, "utf8").catch(() => "")))).join("\n");

  await page.getByRole("link", { name: "Account Not signed in" }).click();
  await signInWithCode(page, microsoft);
  expect(await hasCredential(first, PLAYER_ID)).toBe(true);
  expect(await inFiles()).not.toContain("marked");
  await first.finish();
  expect(await hasCredential(first, PLAYER_ID)).toBe(true);

  // After the restart the player is asked for nothing, and the face is there as well.
  microsoft.answers.push(renewed, ...restOfTheWay);
  const second = await startApp(inject("executable"), dataFolder, services);
  const again = second.page;
  const account = again.getByRole("link", { name: "PixelMarten Microsoft account" });
  await account.waitFor();
  expect(await account.locator("rect").count()).toBe(64);
  await expect.poll(() => microsoft.answers.length).toBe(0);

  // Sign out, with the keyboard, in the smallest window, where every control is inside.
  await again.setViewportSize({ width: 960, height: 600 });
  await account.click();
  await again.getByText("The session renews by itself.").waitFor();
  // The ID is copied and never shown. The clipboard is the one of the user, so nothing is written to it.
  const copied = await again.evaluateHandle(() => {
    const texts: string[] = [];
    navigator.clipboard.writeText = (text) => Promise.resolve(void texts.push(text));
    return texts;
  });
  await again.getByRole("button", { name: "Copy player ID" }).click();
  await again.getByText("Copied. You can paste it now.").waitFor();
  expect(await copied.jsonValue()).toEqual([PLAYER_ID.replace(/(.{8})(.{4})(.{4})(.{4})/, "$1-$2-$3-$4-")]);
  expect(await again.locator("body").innerText()).not.toContain(PLAYER_ID.slice(0, 8));
  expect(await filledActions(again)).toEqual([]);
  expect(await again.locator("main").innerText()).not.toMatch(TECHNICAL);
  const layout = await again.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
    outside: [...document.querySelectorAll("a, button, select, summary")].filter(
      (control) => control.getBoundingClientRect().bottom > innerHeight,
    ).length,
  }));
  expect(layout).toEqual({ sideways: 0, outside: 0 });
  await again.getByRole("button", { name: "Sign out" }).press("Enter");
  await again.getByRole("heading", { name: "Sign in to play" }).waitFor();
  await expect.poll(() => again.evaluate(() => (document.activeElement as HTMLElement).innerText)).toBe("Sign in to play");
  expect(await hasCredential(second, PLAYER_ID)).toBe(false);
  expect(await inFiles()).not.toContain("PixelMarten");
  await second.finish();

  const third = await startApp(inject("executable"), dataFolder, services);
  await third.page.getByRole("link", { name: "Account Not signed in" }).click();
  await signInWithCode(third.page, microsoft);
  await third.finish();

  // With a damaged file the screen says so, and the next sign-in is kept as before.
  await writeFile(path.join(dataFolder, "accounts.json"), "{");
  const fourth = await startApp(inject("executable"), dataFolder, services);
  await fourth.page.getByRole("link", { name: "Account Not signed in" }).click();
  await fourth.page.getByText("The file accounts.json is damaged. Sign in again.").waitFor();
  await signInWithCode(fourth.page, microsoft);
  await fourth.finish();
  microsoft.answers.push(renewed, ...restOfTheWay);
  const fifth = await startApp(inject("executable"), dataFolder, services);
  await fifth.page.getByRole("link", { name: "PixelMarten Microsoft account" }).waitFor();
  await fifth.finish();
});
