import { mkdir, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { aPng } from "./mods";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";
import { byte, compound, int, levelDat, moment, putWorld, text } from "./worlds";

const LONG = "The world with a name that goes on for much longer than the column has room for in any window";

test.skipIf(!inject("testBuild"))("G3-15 The Worlds tab says what each world is and which version saved it", async () => {
  // The game that the instance has came out on 17 Dec 2026.
  const server = await mojang(modrinth([]).answers, { "26.2": "2026-06-01", "26.9": "2026-12-20" });
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  await page.setViewportSize({ width: 1280, height: 800 });
  await mkdir(path.join(dataFolder, "instances", "survival"), { recursive: true });
  await writeFile(path.join(dataFolder, "instances", "survival", "instance.json"), JSON.stringify({ schema: 1, name: "Survival", game: { version: "1.1", type: "release" } }));
  const comeBack = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const looks = async (what: string) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
  };
  const tab = main.getByRole("link", { name: /^Worlds/ });
  /** What the rows say, without the menu. */
  const rows = () => main.getByRole("table").locator("tbody tr").evaluateAll((rows) => rows.map((row) => [...row.children].slice(0, -1).map((cell) => (cell as HTMLElement).innerText.replaceAll(/\s+/g, " ").trim())));

  await comeBack();
  // The list of the versions says when each came out, and the launcher has it since the first new instance.
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByText(/^Will download Minecraft 1\.1/).waitFor();
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage Survival" }).click();
  await tab.click();
  await main.getByText("No worlds yet. Press Play and create one in the game.").waitFor();
  await looks("no worlds");

  const day = (at: number) => new Date(2026, 10, at, 12);
  const world = (name: string, at: number, mode: number, version: string, more = {}) =>
    levelDat({ LevelName: text(name), GameType: int(mode), LastPlayed: moment(day(at)), Version: compound({ Name: text(version) }), ...more });
  const kilobytes = (count: number) => Buffer.alloc(count * 1024);
  // The layout until 1.21.11, and that from 26.1 on, which has the areas and the players elsewhere.
  await putWorld(dataFolder, "survival", "Oakridge", { "level.dat": world("Oakridge", 20, 0, "1.1"), "icon.png": aPng(64, [90, 160, 90]), "region/r.0.0.mca": kilobytes(3 * 1024), "playerdata/me.dat": kilobytes(1) });
  await putWorld(dataFolder, "survival", "New", { "level.dat": world(LONG, 19, 0, "26.9", { difficulty_settings: compound({ hardcore: byte(1) }) }), "dimensions/minecraft/overworld/region/r.0.0.mca": kilobytes(2 * 1024) });
  await putWorld(dataFolder, "survival", "Old", { "level.dat": world("Flat test", 18, 1, "26.2") });
  await putWorld(dataFolder, "survival", "Old (1)", { "level.dat": world("Flat test", 17, 2, "1.1") });
  await putWorld(dataFolder, "survival", "Broken", { "level.dat": "this file is damaged", "region/r.0.0.mca": kilobytes(1024) });
  // It is no world.
  await mkdir(path.join(dataFolder, "instances", "survival", ".minecraft", "saves", "Notes"));
  await comeBack();
  await expect.poll(async () => (await rows()).map(([name]) => name)).toEqual([
    "Oakridge",
    `${LONG} Saved in 26.9. This instance is older, so the world may not open or may lose blocks.`,
    "Flat test Folder: Old Saved in 26.2. Minecraft converts it for good when you open it. Play makes a backup first.",
    "Flat test Folder: Old (1)",
    "Broken This world is damaged. Minecraft may offer to repair it.",
  ]);
  expect((await rows()).map((row) => row.slice(1))).toEqual([
    ["Survival", expect.stringMatching(/^20 /), "3.0 MB"],
    ["Hardcore", expect.stringMatching(/^19 /), "2.0 MB"],
    ["Creative", expect.stringMatching(/^18 /), expect.stringMatching(/B$/)],
    ["Adventure", expect.stringMatching(/^17 /), expect.stringMatching(/B$/)],
    ["", "", "1.0 MB"],
  ]);
  await expect.poll(() => tab.innerText()).toMatch(/^Worlds\s*5$/);
  await main.getByRole("row", { name: "Oakridge" }).locator("img").waitFor();
  expect(await main.getByRole("table").locator("img").count()).toBe(1);
  await looks("worlds");
  expect(await filledActions(page)).toEqual(["Sign in"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);

  // The menu is there for the keyboard as well. Its entry would open a window of the system.
  await main.getByRole("button", { name: `More for ${LONG}` }).focus();
  await page.keyboard.press("Enter");
  await page.getByRole("menuitem", { name: "Show in folder" }).waitFor();
  await page.keyboard.press("Escape");
  await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe(`More for ${LONG}`);

  // One that is gone says so and leaves the list, and no window opens.
  await rm(path.join(dataFolder, "instances", "survival", ".minecraft", "saves", "Broken"), { recursive: true });
  await main.getByRole("button", { name: "More for Broken" }).click();
  await page.getByRole("menuitem", { name: "Show in folder" }).click();
  const gone = main.getByText("The folder with the worlds has no Broken any more.");
  await gone.waitFor();
  await expect.poll(async () => (await rows()).length).toBe(4);

  // Another world is there when the player comes back from the game.
  await putWorld(dataFolder, "survival", "Fresh", { "level.dat": world("Fresh", 21, 3, "1.1") });
  await comeBack();
  await expect.poll(async () => (await rows())[0]?.slice(0, 2)).toEqual(["Fresh", "Spectator"]);
  expect(await gone.count()).toBe(0);
  await app.finish();
});
