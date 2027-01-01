import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";
import { int, levelDat, moment, putWorld, text, compound } from "./worlds";

test.skipIf(!inject("testBuild"))("G3-18 Worlds that the game is about to change get a backup when Play is pressed", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instance = path.join(dataFolder, "instances", "survival");
  const backups = path.join(instance, "backups");
  await page.setViewportSize(WINDOWS[0]!);
  await mkdir(instance, { recursive: true });
  const file = path.join(instance, "instance.json");
  await writeFile(file, JSON.stringify({ schema: 1, name: "Survival", game: { version: "1.1", type: "release" } }));
  const played = moment(new Date(2026, 10, 20, 12));
  await putWorld(dataFolder, "survival", "Oakridge", { "level.dat": levelDat({ LevelName: text("Oakridge"), LastPlayed: played, Version: compound({ Name: text("1.0") }) }), "region/r.0.0.mca": "a house" });
  await putWorld(dataFolder, "survival", "Mine", { "level.dat": levelDat({ LevelName: text("Mine"), GameType: int(0), LastPlayed: played }) });
  // Nothing can be written there.
  await writeFile(backups, "no folder");
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();

  // Without the backup the game does not start by itself, and the player can want it all the same.
  const playedAt = async () => (JSON.parse(await readFile(file, "utf8")) as { lastPlayed?: number }).lastPlayed;
  await main.getByRole("button", { name: "Play Survival" }).click();
  const steps = main.getByRole("region", { name: "Launch steps" });
  const step = steps.getByRole("listitem").filter({ hasText: "Backing up worlds that the game is about to change" });
  await step.getByRole("alert").waitFor({ timeout: 20_000 });
  expect(await step.getByRole("button").allInnerTexts()).toEqual(["Try again", "Start without a backup"]);
  expect(await playedAt()).toBeUndefined();
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
  }
  await page.setViewportSize(WINDOWS[0]!);
  expect(await steps.innerText()).not.toMatch(TECHNICAL);
  expect((await filledActions(page)).length).toBeLessThanOrEqual(1);
  await step.getByRole("button", { name: "Start without a backup" }).click();
  await expect.poll(playedAt, { timeout: 20_000 }).toBeGreaterThan(0);

  /** Presses Play at the top of the instance once the last game has ended, and waits until the next one has ended too. */
  const play = async () => {
    const button = main.getByRole("button", { name: "Play Survival", exact: true });
    await button.waitFor({ timeout: 20_000 });
    const before = await playedAt();
    // The launcher writes down whole seconds.
    await expect.poll(() => Math.floor(Date.now() / 1000)).toBeGreaterThan(before!);
    await button.click();
    await expect.poll(playedAt, { timeout: 20_000 }).toBeGreaterThan(before!);
    await button.waitFor({ timeout: 20_000 });
  };
  const zips = async () => (await readdir(backups)).map((name) => name.replace(/, .*/, "")).sort();

  // The world of another version has one backup then, however often the game starts.
  await rm(backups);
  await play();
  expect(await zips()).toEqual(["Oakridge"]);
  await play();
  expect(await zips()).toEqual(["Oakridge"]);

  // A mod is gone that had added something to the worlds, so the other one gets its backup as well.
  const kept = JSON.parse(await readFile(file, "utf8")) as object;
  await writeFile(file, JSON.stringify({ ...kept, worldMods: ["create"] }));
  await play();
  expect(await zips()).toEqual(["Mine", "Oakridge"]);

  // The details of each world say why.
  await main.getByRole("link", { name: /^Worlds/ }).click();
  for (const [world, why] of [["Oakridge", /^Before you played with another version, /], ["Mine", /^Before you played without some of its mods, /]] as const) {
    await main.getByRole("link", { name: world, exact: true }).click();
    await main.getByText(why).waitFor();
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${world} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[0]!);
    await main.getByRole("region", { name: "Worlds" }).getByRole("link", { name: "Worlds", exact: true }).click();
  }
});
