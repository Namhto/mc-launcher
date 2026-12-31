import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { contentOf, type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, WIDTHS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", downloads: 900, needs: ["Glass"] },
  { name: "Glass", downloads: 800 },
  { name: "Candles", downloads: 500 },
  { name: "Torches", downloads: 400 },
];

test.skipIf(!inject("testBuild"))("G2-16 Mods are updated, and the last update can be taken back", async () => {
  const source = modrinth(MODS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await writeFile(path.join(mods, "mine.jar"), "my own mod");
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const files = async () => (await readdir(mods)).sort();
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const found = (name: string) => main.locator(".rows .row").filter({ has: page.locator(".row-name", { hasText: new RegExp(`^${name}$`) }) });
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  const asked = (end: string) => source.asked.filter(({ pathname }) => pathname.endsWith(end)).length;

  // The mods come from Add mods, which leads back to the tab.
  await main.getByRole("link", { name: "Manage Modded" }).click();
  await row("mine.jar").getByText("Added by hand").waitFor();
  await main.getByRole("link", { name: "Add mods" }).click();
  for (const name of ["Lamps", "Candles", "Torches"]) {
    await button(`Install ${name}`).click();
    await found(name).getByText("Installed").waitFor();
  }
  expect(await files()).toEqual(["candles.jar", "glass.jar", "lamps.jar", "mine.jar", "torches.jar"]);
  for (const name of ["Lamps", "Glass", "Candles"]) MODS.find((mod) => mod.name === name)!.hasNewer = true;
  const before = asked("/version_files/update");
  await main.getByRole("link", { name: "Modded" }).click();
  // The card and the row say it too.
  await main.getByText("3 updates available.").waitFor();
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Instances" }).click();
  for (const layout of ["List", "Cards"]) {
    await button(layout).click();
    await main.getByText("3 updates", { exact: true }).waitFor();
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }
  await main.getByRole("link", { name: "Manage Modded" }).click();

  // One question finds all of them.
  await main.getByText("3 updates available.").waitFor();
  expect(asked("/version_files/update")).toBe(before + 1);
  for (const name of ["Lamps", "Glass", "Candles"]) await row(name).getByText("Update available").waitFor();
  await row("Torches").getByText("Up to date").waitFor();
  expect((await filledActions(page)).length).toBeLessThanOrEqual(1);
  for (const size of [{ width: 1280, height: 800 }, { width: 960, height: 600 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }

  // One mod alone.
  await button("More for Candles").click();
  await page.getByRole("menuitem", { name: "Update this mod" }).click();
  await row("Candles").getByText("Up to date").waitFor();
  await main.getByText("Updated: Candles", { exact: true }).waitFor();
  expect(await files()).toEqual(["candles-2.jar", "glass.jar", "lamps.jar", "mine.jar", "torches.jar"]);
  await main.getByText("2 updates available.").waitFor();

  // A file that is not the right one changes nothing.
  const good = async () => ({ files: await files(), lock: await readFile(path.join(folder, "content.lock.json"), "utf8"), old: await readdir(path.join(folder, "history")) });
  const now = await good();
  const glass = MODS.find((mod) => mod.name === "Glass")!;
  glass.isDamaged = true;
  await button("Update all").click();
  await main.getByText(/Nothing was changed\.$/).waitFor({ timeout: 30_000 });
  expect(await good()).toEqual(now);
  expect(await readdir(path.join(dataFolder, "cache", "mods"))).toEqual([]);
  glass.isDamaged = false;

  // All that are left, and one press back.
  await button("Update all").click();
  await main.getByText("Updated: Glass, Lamps", { exact: true }).waitFor({ timeout: 30_000 });
  await expect.poll(() => main.getByText("Update available").count()).toBe(0);
  expect(await main.getByText(/available\.$/).count()).toBe(0);
  expect(await files()).toEqual(["candles-2.jar", "glass-2.jar", "lamps-2.jar", "mine.jar", "torches.jar"]);
  expect(await readFile(path.join(mods, "glass-2.jar"), "utf8")).toBe(contentOf(glass, true));
  expect(await readdir(path.join(folder, "history"))).toHaveLength(1);
  // Go back stands beside what was updated, above the mods, and goes away with it when they are scrolled.
  const goBack = button("Go back to the mods from before the update");
  const line = (await main.getByText("Updated: Glass, Lamps", { exact: true }).boundingBox())!;
  const at = (await goBack.boundingBox())!;
  expect(Math.abs(at.y + at.height / 2 - line.y - line.height / 2)).toBeLessThan(2);
  expect(at.y + at.height).toBeLessThan((await main.getByRole("table").boundingBox())!.y);
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await expect.poll(async () => (await goBack.boundingBox())!.y).toBeLessThan(at.y);
  await page.evaluate(() => window.scrollTo(0, 0));
  // The card says nothing any more about what is up to date now.
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Instances" }).click();
  await main.getByText("5 mods", { exact: false }).first().waitFor();
  expect(await main.getByText(/ updates?$/).count()).toBe(0);
  await main.getByRole("link", { name: "Manage Modded" }).click();
  // Later the line says when that was.
  await main.getByRole("link", { name: /^Settings/ }).click();
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByText(/^Updated on .*: Glass, Lamps\. The files from before are kept until the next update\.$/).waitFor();
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  // Another message has a line of its own above, and the button stays beside its sentence.
  await main.getByRole("button", { name: "More for Mods" }).click();
  await page.getByRole("menuitem", { name: "Check for updates now" }).click();
  const [ofCheck, ofUpdate, ofBack] = [main.getByText("No newer versions found."), main.getByText(/^Updated on /), goBack];
  const box = async (part: typeof goBack) => (await part.boundingBox())!;
  await ofCheck.waitFor();
  expect((await box(ofCheck)).y + (await box(ofCheck)).height).toBeLessThanOrEqual((await box(ofBack)).y);
  expect(Math.abs((await box(ofUpdate)).y + (await box(ofUpdate)).height / 2 - (await box(ofBack)).y - 22)).toBeLessThan(2);
  expect((await box(ofUpdate)).width).toBeGreaterThan(400);
  await button("Go back to the mods from before the update").click();
  await main.getByText("The mods are as before the update").waitFor();
  expect(await files()).toEqual(["candles-2.jar", "glass.jar", "lamps.jar", "mine.jar", "torches.jar"]);
  expect(await readFile(path.join(mods, "glass.jar"), "utf8")).toBe(contentOf(glass));
  expect(await readFile(path.join(mods, "mine.jar"), "utf8")).toBe("my own mod");
  expect(await readdir(path.join(folder, "history"))).toEqual([]);
  await main.getByText("2 updates available.").waitFor();
  expect(await button("Go back to the mods from before the update").count()).toBe(0);
  await app.finish();
});
