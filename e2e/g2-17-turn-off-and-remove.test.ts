import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { frameProblems, WIDTHS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", downloads: 900, needs: ["Glass"] },
  { name: "Glass", downloads: 800, needs: ["Sand"] },
  { name: "Sand", downloads: 700 },
  { name: "Candles", downloads: 500, needs: ["Sand"] },
  { name: "Torches", downloads: 400 },
];

test.skipIf(!inject("testBuild"))("G2-17 A mod is turned off, on and removed, also while the game runs", async () => {
  const source = modrinth(MODS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" });
  const { page, dataFolder, recycleBin } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const game = path.join(folder, ".minecraft");
  const mods = path.join(game, "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await writeFile(path.join(game, "stand-in-java.txt"), "wait\n");
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const files = async () => (await readdir(mods)).sort();
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const toggle = (name: string) => main.getByRole("switch", { name, exact: true });
  const remove = async (name: string) => {
    await main.getByRole("button", { name: `More for ${name}`, exact: true }).click();
    await page.getByRole("menuitem", { name: "Remove" }).click();
    return page.getByRole("dialog", { name: `Remove ${name}?` });
  };
  const lock = async () => {
    const all = JSON.parse(await readFile(path.join(folder, "content.lock.json"), "utf8")) as { content: { name: string; enabled: boolean }[] };
    return all.content.map(({ name, enabled }) => `${name} ${enabled ? "on" : "off"}`).sort();
  };
  const countOnTheTab = () => main.getByRole("navigation").getByRole("link", { name: /^Mods/ }).innerText();

  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByRole("link", { name: "Add mods" }).click();
  for (const name of ["Lamps", "Candles", "Torches"]) {
    await main.getByRole("button", { name: `Install ${name}`, exact: true }).click();
    await main.locator(".rows .row").filter({ hasText: name }).first().getByText("Installed").waitFor();
  }
  await main.getByRole("link", { name: "Modded" }).click();
  await writeFile(path.join(mods, "mine.jar"), "my own mod");

  // Off is another name, and on is the name from before. The switch keeps the keyboard.
  await toggle("Torches").focus();
  await page.keyboard.press("Space");
  await row("Torches").getByText("Turned off", { exact: true }).waitFor();
  expect(await files()).toEqual(["candles.jar", "glass.jar", "lamps.jar", "mine.jar", "sand.jar", "torches.jar.disabled"]);
  expect(await lock()).toContain("Torches off");
  expect(await toggle("Torches").evaluate((one) => one === document.activeElement)).toBe(true);
  await page.keyboard.press("Space");
  await row("Torches").getByText("Up to date", { exact: true }).waitFor();
  expect(await files()).toEqual(["candles.jar", "glass.jar", "lamps.jar", "mine.jar", "sand.jar", "torches.jar"]);
  for (const size of [{ width: 1280, height: 800 }, { width: 960, height: 600 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }

  // Only Lamps needs Glass. Glass and Candles need Sand. Nobody knows what the file of the player needs.
  let dialog = await remove("Lamps");
  const libraries = dialog.getByRole("checkbox", { name: "Also remove what nothing else needs: Glass" });
  await libraries.waitFor();
  expect(await libraries.isChecked()).toBe(false);
  await dialog.getByText("MC Launcher cannot tell what these other mods need: mine.jar.").waitFor();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  dialog = await remove("Sand");
  await dialog.getByText("Candles, Glass need it and will not work without it.").waitFor();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  dialog = await remove("mine.jar");
  await dialog.getByRole("button", { name: "Remove" }).click();
  await main.getByText("Removed: mine.jar").waitFor();
  expect(await readFile(path.join(recycleBin, "mine.jar"), "utf8")).toBe("my own mod");
  dialog = await remove("Lamps");
  await libraries.waitFor();
  expect(await libraries.isChecked()).toBe(true);
  await dialog.getByRole("button", { name: "Remove" }).click();
  await main.getByText("Removed: Lamps, Glass").waitFor();
  expect(await files()).toEqual(["candles.jar", "sand.jar", "torches.jar"]);
  expect((await readdir(recycleBin)).sort()).toEqual(["glass.jar", "lamps.jar", "mine.jar"]);
  expect(await lock()).toEqual(["Candles on", "Sand on", "Torches on"]);
  // The tab has its number in a large window.
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect.poll(countOnTheTab).toMatch(/^Mods\s*3$/);

  // While the game runs its files stay, and the rows say what comes.
  await main.getByRole("button", { name: "Play Modded" }).click();
  await main.getByRole("button", { name: "Stop game" }).waitFor({ timeout: 30_000 });
  await toggle("Torches").click();
  await row("Torches").getByText("Turned off once the game has ended").waitFor();
  dialog = await remove("Candles");
  await dialog.getByText("Its file goes to the recycle bin once the game has ended.").waitFor();
  await dialog.getByRole("checkbox", { name: "Also remove what nothing else needs: Sand" }).waitFor();
  await dialog.getByRole("button", { name: "Remove" }).click();
  for (const name of ["Candles", "Sand"]) await row(name).getByText("Removed once the game has ended").waitFor();
  await main.getByRole("button", { name: "Keep Sand" }).click();
  await toggle("Sand").waitFor();
  expect(await files()).toEqual(["candles.jar", "sand.jar", "torches.jar"]);
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  await main.getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await row("Torches").getByText("Turned off", { exact: true }).waitFor({ timeout: 20_000 });
  expect(await files()).toEqual(["sand.jar", "torches.jar.disabled"]);
  expect(await lock()).toEqual(["Sand on", "Torches off"]);
  await expect.poll(countOnTheTab).toMatch(/^Mods\s*2$/);
  await app.finish();
});
