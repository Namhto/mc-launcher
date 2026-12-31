import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { archive } from "./mods";
import { frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const resources = (name: string, format: number) => archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { description: `${name} blocks`, pack_format: format } }))]]);
const shaders = (content: string) => archive([["shaders/final.fsh", Buffer.from(content)]]);

test.skipIf(!inject("testBuild"))("G3-13 Packs are copied from another instance", async () => {
  const sun = shaders("sun");
  const server = await mojang(modrinth([{ name: "Old Sun", kind: "shader", jar: sun, builds: [{ game: "1.21.1" }] }]).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = (id: string, ...more: string[]) => path.join(dataFolder, "instances", id, ".minecraft", ...more);
  const instance = async (id: string, name: string, version: string, lastPlayed: number) => {
    for (const kind of ["resourcepacks", "shaderpacks", "config"]) await mkdir(folder(id, kind), { recursive: true });
    await writeFile(path.join(folder(id), "..", "instance.json"), JSON.stringify({ schema: 1, name, game: { version, type: "release" }, lastPlayed }));
  };
  await instance("pvp", "PvP", "1.8.9", 0);
  await instance("survival", "Survival", "1.21.1", 1_700_000_000);
  await instance("older", "Older", "1.8.9", 1_600_000_000);
  await instance("empty", "Empty", "1.8.9", 1_800_000_000);
  const [fits, newer] = [resources("Fits", 1), resources("Newer", 34)];
  await writeFile(folder("survival", "resourcepacks", "Fits.zip"), fits);
  await writeFile(folder("survival", "resourcepacks", "Newer.zip"), newer);
  await mkdir(folder("survival", "resourcepacks", "Folder"));
  await writeFile(folder("survival", "resourcepacks", "Folder", "pack.mcmeta"), "{}");
  await writeFile(folder("older", "resourcepacks", "Mine.zip"), resources("Mine", 1));
  await writeFile(folder("survival", "shaderpacks", "Sun.zip"), sun);
  await writeFile(folder("survival", "shaderpacks", "Mist.zip"), shaders("mist"));
  await writeFile(folder("survival", "config", "iris.properties"), "shaderPack=Sun.zip\n");
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const dialog = page.getByRole("dialog");
  const copy = dialog.getByRole("button", { name: "Copy packs" });
  const open = async (list: string) => {
    await main.getByRole("button", { name: `More for ${list}` }).click();
    await page.getByRole("menuitem", { name: "Copy packs from another instance" }).click();
    await dialog.getByRole("checkbox").first().waitFor();
  };
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const news = (text: string) => main.getByRole("status").filter({ hasText: text }).waitFor();

  // The keyboard begins in the choice of the instance. The one that was played last has no packs. Of the one before it each pack says how it goes with this game.
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();
  await open("Resource packs");
  expect(await dialog.getByRole("combobox", { name: "Copy from" }).evaluate((one) => one === document.activeElement)).toBe(true);
  expect(await dialog.getByRole("listitem").allInnerTexts()).toEqual([
    expect.stringMatching(/^Fits\s+Fits blocks$/),
    expect.stringMatching(/^Folder\s+It is a folder, and only zip files can be copied$/),
    expect.stringMatching(/^Newer\s+Made for 1\.21\. Some of its textures may not show\.$/),
  ]);
  expect(await dialog.getByRole("checkbox", { name: /^Folder/ }).isDisabled()).toBe(true);
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
    const box = (await dialog.boundingBox())!;
    expect(box.y >= 0 && box.y + box.height <= size.height).toBe(true);
  }
  await page.setViewportSize({ width: 1280, height: 800 });

  // Nothing is copied without a tick, and another instance can be chosen.
  await copy.click();
  await dialog.getByText("Tick the packs that you want to copy.").waitFor();
  const from = dialog.getByRole("combobox", { name: "Copy from" });
  const place = await from.boundingBox();
  await choose(from, /^Older/);
  await dialog.getByRole("checkbox", { name: /^Mine/ }).waitFor();
  // It stays where it is, whatever it brings.
  expect(await from.boundingBox()).toEqual(place);
  await choose(from, /^Survival/);
  // One box ticks what can be copied.
  await dialog.getByRole("checkbox", { name: "All packs that can be copied" }).check();
  expect(await dialog.getByRole("listitem").getByRole("checkbox", { checked: true }).count()).toBe(2);
  await copy.click();
  await news("Added: Fits, Newer");
  await row("Newer").getByText("May miss textures").waitFor();
  expect(await readFile(folder("pvp", "options.txt"), "utf8")).toContain('resourcePacks:["Newer.zip","file/Newer.zip","Fits.zip","file/Fits.zip"]');

  // They are files of this instance: what becomes of the ones there changes nothing here.
  await writeFile(folder("survival", "resourcepacks", "Fits.zip"), "something else");
  expect(await readFile(folder("pvp", "resourcepacks", "Fits.zip"))).toEqual(fits);
  expect(await readFile(folder("survival", "resourcepacks", "Newer.zip"))).toEqual(newer);
  expect(await readdir(folder("survival"))).not.toContain("options.txt");

  // Modrinth says for which version a shader pack is made. The one in use there is the first.
  await main.getByRole("link", { name: "Shader packs" }).click();
  await open("Shader packs");
  expect(await dialog.getByRole("listitem").allInnerTexts()).toEqual([expect.stringMatching(/^Sun\s+Made for 1\.21\.1\. It may not work with 1\.8\.9\.$/), "Mist"]);
  await dialog.getByRole("checkbox", { name: "Mist" }).check();
  await dialog.getByRole("checkbox", { name: /^Sun/ }).check();
  await copy.click();
  await news("Added: Sun, Mist");
  expect((await readdir(folder("pvp", "shaderpacks"))).sort()).toEqual(["Mist.zip", "Sun.zip"]);
  await expect.poll(() => readFile(folder("pvp", "config", "iris.properties"), "utf8")).toContain("shaderPack=Sun.zip");

  // Modrinth has named the one here by now, and nobody knows the other. Neither can come twice.
  await row("Old Sun").waitFor();
  await open("Shader packs");
  expect(await dialog.getByRole("listitem").allInnerTexts()).toEqual([expect.stringMatching(/^Sun\s+In this instance already$/), expect.stringMatching(/^Mist\s+In this instance already$/)]);
  await dialog.getByText("No pack of this instance can be copied.").waitFor();
  expect(await copy.count()).toBe(0);
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });
  await app.finish();
});
