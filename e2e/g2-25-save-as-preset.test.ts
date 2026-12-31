import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", downloads: 900, needs: ["Glass"] },
  { name: "Glass", downloads: 800 },
  { name: "Candles", downloads: 500 },
  { name: "Torches", downloads: 400 },
];

test.skipIf(!inject("testBuild"))("G2-25 The mods of an instance become a preset", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await page.setViewportSize(WINDOWS[1]!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const ask = async () => {
    await main.getByRole("button", { name: "More for Mods" }).click();
    await page.getByRole("menuitem", { name: "Save these mods as a preset" }).click();
    return page.getByRole("dialog", { name: "Save these mods as a preset" });
  };

  await main.getByRole("link", { name: "Manage Modded" }).click();
  // With a file of the player alone there is nothing for a preset.
  await writeFile(path.join(mods, "mine.jar"), "my own mod");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("row", { name: "mine.jar" }).waitFor();
  const without = await ask();
  await without.getByText("None of these mods can go into a preset.").waitFor();
  await without.getByRole("button", { name: "Close" }).click();

  await main.getByRole("link", { name: "Add mods" }).click();
  for (const name of ["Lamps", "Candles", "Torches"]) {
    await main.getByRole("button", { name: `Install ${name}`, exact: true }).click();
    await main.locator(".rows .row").filter({ hasText: name }).first().getByText("Installed").waitFor();
  }
  await main.getByRole("link", { name: "Modded" }).click();
  await rename(path.join(mods, "torches.jar"), path.join(mods, "torches.jar.disabled"));
  for (let at = 0; at < 30; at++) await writeFile(path.join(mods, `${"w".repeat(60)}-${at}.jar`), `my own mod ${at}`);

  const dialog = await ask();
  await dialog.getByText("2 mods go into the preset: Lamps, Candles").waitFor();
  await dialog.getByText("The libraries that they need come again when you apply the preset.").waitFor();
  await dialog.getByText(/^Added by hand, so a preset cannot hold them: mine\.jar, w+-0\.jar/).waitFor();
  await dialog.getByText("Turned off, so they stay out: Torches").waitFor();
  const name = dialog.getByRole("textbox", { name: "Name of the preset" });
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
    // The field has the keyboard, so it is there to be seen, however many files are named above it.
    const [field, box] = await Promise.all([name.boundingBox(), dialog.locator(".dialog-content").boundingBox()]);
    expect(field!.y).toBeGreaterThanOrEqual(box!.y);
    expect(field!.y + field!.height).toBeLessThanOrEqual(box!.y + box!.height);
  }
  expect(await name.inputValue()).toBe("Modded");
  // Why it was not saved is there to be seen too, below all those files.
  await page.setViewportSize(WINDOWS[1]!);
  await name.fill("");
  await page.keyboard.press("Enter");
  const refused = dialog.getByText("Give the preset a name.");
  await refused.waitFor();
  const [said, room] = await Promise.all([refused.boundingBox(), dialog.locator(".dialog-content").boundingBox()]);
  expect(said!.y).toBeGreaterThanOrEqual(room!.y);
  expect(said!.y + said!.height).toBeLessThanOrEqual(room!.y + room!.height + 1);
  await name.fill("My lights");
  await page.keyboard.press("Enter");

  // The preset is there to be seen, with what the player chose and no more.
  await main.getByRole("heading", { level: 1, name: "My lights" }).waitFor();
  const table = main.getByRole("table", { name: "Mods of the preset" });
  await expect.poll(() => table.locator("tbody .row-name-short").allInnerTexts()).toEqual(["Lamps", "Candles"]);
  const file = JSON.parse(await readFile(path.join(dataFolder, "presets", "my-lights.json"), "utf8")) as { entries: unknown[] };
  expect(file.entries).toEqual([
    { source: "modrinth", project: "mod00000", slug: "mod00000" },
    { source: "modrinth", project: "mod00002", slug: "mod00002" },
  ]);
  // Back leads to the mods, which are as they were.
  await page.goBack();
  await main.getByRole("row", { name: "Lamps" }).waitFor();

  // Without mods the Resource packs tab has it, and says why there is nothing for a preset.
  const plain = path.join(dataFolder, "instances", "plain");
  await mkdir(path.join(plain, ".minecraft", "resourcepacks"), { recursive: true });
  await writeFile(path.join(plain, "instance.json"), JSON.stringify({ ...kept, name: "Plain", loader: undefined }));
  await writeFile(path.join(plain, ".minecraft", "resourcepacks", "Mine.zip"), "my own pack");
  await main.getByRole("link", { name: "Instances" }).click();
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Plain" }).click();
  await main.getByRole("link", { name: /^Resource packs/ }).click();
  await main.getByRole("button", { name: "More for Resource packs" }).click();
  await page.getByRole("menuitem", { name: "Save these packs as a preset" }).click();
  const packs = page.getByRole("dialog", { name: "Save these packs as a preset" });
  await packs.getByText("None of these packs can go into a preset.").waitFor();
  await packs.getByText("Turned off, so they stay out: Mine.zip").waitFor();
  await app.finish();
});
