import { randomBytes } from "node:crypto";
import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Locator } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { aPng } from "./mods";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";
import { int, levelDat, moment, putWorld, text } from "./worlds";

/** As in a real world, it cannot be packed any further, so a changed byte of it still unpacks. */
const REGION = randomBytes(3 * 1024 * 1024);

const LONG = "The world with a name that goes on for much longer than the column has room for in any window";

test.skipIf(!inject("testBuild"))("G3-17 A world is backed up, restored and deleted", async () => {
  const server = await mojang(modrinth([]).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instance = path.join(dataFolder, "instances", "survival");
  const saves = path.join(instance, ".minecraft", "saves");
  await page.setViewportSize({ width: 1280, height: 800 });
  await mkdir(instance, { recursive: true });
  await writeFile(path.join(instance, "instance.json"), JSON.stringify({ schema: 1, name: "Survival", game: { version: "1.1", type: "release" } }));
  const world = (name: string, day: number) => levelDat({ LevelName: text(name), GameType: int(0), LastPlayed: moment(new Date(2026, 10, day, 12)) });
  await putWorld(dataFolder, "survival", "Oakridge", { "level.dat": world("Oakridge", 20), "icon.png": aPng(64, [90, 160, 90]), "region/r.0.0.mca": "the first house" });
  await putWorld(dataFolder, "survival", "Long", { "level.dat": world(LONG, 19), "region/r.0.0.mca": REGION });

  const looks = async (what: string) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
    expect(await main.innerText()).not.toMatch(TECHNICAL);
    // Play is the filled button of this screen, once somebody is signed in.
    expect(await filledActions(page)).toEqual(["Sign in"]);
  };
  const zips = async () => (await readdir(path.join(instance, "backups")).catch(() => [])).sort();
  const house = (folder: string) => readFile(path.join(saves, folder, "region", "r.0.0.mca"), "utf8");
  const news = (words: string) => main.getByRole("status").getByText(words, { exact: true }).waitFor();
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  const choose = async (menu: string, entry: string) => {
    await button(menu).click();
    await page.getByRole("menuitem", { name: entry }).click();
  };
  const dialog = page.getByRole("dialog");
  const inDialog = (name: string) => dialog.getByRole("button", { name, exact: true });
  /** The backups of the group with this name, by what they are called. */
  const backups = (group: string) =>
    main
      .getByRole("region", { name: group, exact: true })
      .locator("[data-row]")
      .evaluateAll((rows) => rows.map((row) => row.getAttribute("aria-label")!));

  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Survival" }).click();
  await main.getByRole("link", { name: /^Worlds/ }).click();
  await main.getByRole("row", { name: "Oakridge" }).waitFor();
  expect(await main.getByText("Backups of deleted worlds").count()).toBe(0);

  // One press makes the backup, and its file says of which world and from when it is.
  const place = async (name: string) => (await button(name).boundingBox())!.y;
  const before = await place("Back up Oakridge");
  await button("Back up Oakridge").click();
  await news("The backup is ready");
  // A second press finds the same button.
  await expect.poll(() => place("Back up Oakridge")).toBe(before);
  expect(await zips()).toEqual([expect.stringMatching(/^Oakridge, \d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d\.zip$/)]);

  // The details list it, and the list of the worlds does not.
  expect(await main.getByText(/^Made by you/).count()).toBe(0);
  await choose("More for Oakridge", "Details");
  await main.getByRole("heading", { name: "Oakridge" }).waitFor();
  await expect.poll(() => backups("Backups")).toEqual([expect.stringMatching(/^Made by you, /)]);
  await looks("the details of a world");

  // The world comes back beside the one that is there, which stays as it is.
  await writeFile(path.join(saves, "Oakridge", "region", "r.0.0.mca"), "a castle");
  await main.getByRole("button", { name: /^Restore: / }).click();
  await dialog.getByText("As a new world").waitFor();
  await looks("where the world comes back");
  await inDialog("Restore").click();
  await news("The world is back, beside the one that is there now");
  expect([await house("Oakridge"), await house("Oakridge (1)")]).toEqual(["a castle", "the first house"]);
  await main.getByRole("link", { name: "Show the restored world" }).waitFor();
  await looks("the way to the restored world");
  await main.getByRole("link", { name: "Show the restored world" }).click();
  await main.getByText("There is no backup of this world yet.").waitFor();
  await page.goBack();

  // In its place, the one that was there gets a backup.
  await main.getByRole("button", { name: /^Restore: / }).click();
  await dialog.getByText("Replace the world", { exact: true }).click();
  await inDialog("Restore").click();
  await news("The world is back. The one before has a backup of its own.");
  expect(await house("Oakridge")).toBe("the first house");
  await expect.poll(() => backups("Backups")).toEqual([expect.stringMatching(/^Before you restored a backup, /), expect.stringMatching(/^Made by you, /)]);
  await looks("two backups");

  // Back at the list both have their folder below the name, and the keyboard is where it was.
  await main.getByRole("link", { name: "Worlds", exact: true }).click();
  await main.getByText("Folder: Oakridge (1)").waitFor();
  await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe("Oakridge");

  // A world that is deleted leaves a backup, which the tab lists then.
  await choose(`More for ${LONG}`, "Delete");
  await looks("before a world is deleted");
  await inDialog("Delete").click();
  await main.getByRole("region", { name: "Backups of deleted worlds" }).waitFor();
  expect(await readdir(saves)).not.toContain("Long");
  expect(await backups("Backups of deleted worlds")).toEqual([expect.stringContaining(`${LONG}, `)]);
  await looks("the backup of a deleted world");
  // It comes back without a question, because nothing is in its place.
  await main.getByRole("button", { name: `Restore: ${(await backups("Backups of deleted worlds"))[0]}` }).click();
  await main.getByRole("row", { name: LONG }).waitFor();
  expect((await readFile(path.join(saves, "Long", "region", "r.0.0.mca"))).equals(REGION)).toBe(true);
  await expect.poll(() => main.getByText("Backups of deleted worlds").count()).toBe(0);

  // A backup in which one byte is another one changes nothing.
  const made = (await zips()).find((file) => file.startsWith("Long, "))!;
  const whole = await readFile(path.join(instance, "backups", made));
  const broken = Buffer.from(whole);
  broken[broken.length >> 1]! ^= 1;
  await writeFile(path.join(instance, "backups", made), broken);
  await choose(`More for ${LONG}`, "Details");
  await main.getByRole("button", { name: /^Restore: / }).click();
  await inDialog("Restore").click();
  await main.getByText(/is damaged, so nothing was restored\.$/).waitFor();
  await looks("a damaged backup");
  expect((await readdir(saves)).sort()).toEqual(["Long", "Oakridge", "Oakridge (1)"]);

  // As many are kept as the settings say, and those of the other worlds stay.
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Settings" }).click();
  await main.getByText("More options").click();
  await main.getByRole("combobox", { name: /^World backups kept/ }).click();
  await page.getByRole("option", { name: "3", exact: true }).click();
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage Survival" }).click();
  await main.getByRole("link", { name: /^Worlds/ }).click();
  await rm(path.join(saves, "Oakridge (1)"), { recursive: true });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByText("Folder: Oakridge (1)").waitFor({ state: "detached" });
  await main.getByRole("row", { name: "Oakridge" }).getByRole("link", { name: "Oakridge" }).click();
  for (const count of [3, 3]) {
    const before = await zips();
    await button("Back up Oakridge").click();
    await expect.poll(async () => (await zips()).some((file) => !before.includes(file))).toBe(true);
    await expect.poll(async () => (await backups("Backups")).length).toBe(count);
  }
  expect((await zips()).filter((file) => file.startsWith("Oakridge, "))).toHaveLength(3);
  expect(await zips()).toContain(made);

  // The clock was ahead when they were made. The backup of a world that is deleted now stays all the same.
  const older = (await zips()).filter((file) => file.startsWith("Oakridge, "));
  for (const file of older) {
    const zip = await readFile(path.join(instance, "backups", file), "latin1");
    expect(zip).toMatch(/"made":1\d{12}\D/);
    await writeFile(path.join(instance, "backups", file), zip.replace(/"made":1(\d{12}\D)/, '"made":2$1'), "latin1");
  }
  await writeFile(path.join(saves, "Oakridge", "region", "r.0.0.mca"), "a tower");
  await main.getByRole("link", { name: "Worlds", exact: true }).click();
  await choose("More for Oakridge", "Delete");
  await inDialog("Delete").click();
  await main.getByRole("region", { name: "Backups of deleted worlds" }).waitFor();
  const left = (await zips()).filter((file) => file.startsWith("Oakridge, "));
  expect([left.length, left.filter((file) => !older.includes(file)).length]).toEqual([3, 1]);
  await main.getByRole("button", { name: /^Restore: Oakridge, / }).last().click();
  await main.getByRole("row", { name: "Oakridge" }).waitFor();
  expect(await house("Oakridge")).toBe("a tower");

  // In a list that is longer than the smallest window, what was done is in view.
  await rm(path.join(instance, "backups"), { recursive: true });
  for (let number = 1; number <= 12; number++) {
    await putWorld(dataFolder, "survival", `World ${number}`, { "level.dat": world(`World ${number}`, number), "region/r.0.0.mca": "a hut" });
  }
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const inView = async (what: Locator) => {
    const box = (await what.boundingBox())!;
    return box.y >= 0 && box.y + box.height <= 600 - 36;
  };
  const said = (words: string) => main.getByRole("status").getByText(words, { exact: true });
  await button("Back up World 1").click();
  await news("The backup is ready");
  expect(await inView(said("The backup is ready"))).toBe(true);
  await looks("news in a long list");
  await choose("More for World 12", "Delete");
  await inDialog("Delete").click();
  await main.getByRole("region", { name: "Backups of deleted worlds" }).waitFor();
  await page.setViewportSize({ width: 960, height: 600 });
  await main.getByRole("button", { name: /^Restore: World 12, / }).click();
  await news("The world is back");
  const row = main.getByRole("row", { name: "World 12", exact: true });
  await expect.poll(async () => (await row.count()) === 1 && (await inView(row))).toBe(true);
  expect(await inView(said("The world is back"))).toBe(true);
  await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe("World 12");
  await app.finish();
});
