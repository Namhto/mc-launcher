import { copyFile, mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { aPng, archive } from "./mods";
import { filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const file = (description: string) =>
  archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { pack_format: 1, description } }))], ["pack.png", aPng(64, [177, 151, 247])]]);
const pack = (name: string, more: Partial<Mod> = {}): Mod => ({ name, kind: "resourcepack", jar: file(`${name}, the first`), ...more });

const PACKS: Mod[] = [
  pack("Stone and Timber", { categories: ["vanilla-like", "16x"], downloads: 900, newerJar: file("Stone and Timber, the second") }),
  pack("True Ground", { categories: ["realistic", "128x"], downloads: 800, newerJar: file("True Ground, the second") }),
  pack("Violet Night", { categories: ["themed", "8x-"], downloads: 700 }),
  pack("Old Library", { categories: ["vanilla-like", "32x"], downloads: 10_000, builds: [{ game: "1.0" }] }),
  ...Array.from({ length: 12 }, (_, at) => pack(`Part ${at + 1}`, { categories: ["simplistic", "64x"], downloads: 100 - at })),
  pack("W".repeat(90), { downloads: 1 }),
  { name: "Lamps", downloads: 20_000 },
];

test.skipIf(!inject("testBuild"))("G3-8 Resource packs are found on Modrinth, installed and updated", async () => {
  const source = modrinth(PACKS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instances = path.join(dataFolder, "instances");
  for (const [id, name] of [["pvp", "PvP"], ["other", "Other"]] as const) {
    await mkdir(path.join(instances, id, ".minecraft"), { recursive: true });
    await writeFile(path.join(instances, id, "instance.json"), JSON.stringify({ schema: 1, name, game: { version: "1.1", type: "release" } }));
  }
  const game = path.join(instances, "pvp", ".minecraft");
  const files = async () => (await readdir(path.join(game, "resourcepacks"))).sort();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const shown = main.locator(".rows .row-name");
  const line = main.locator(".pages p");
  const names = () => shown.allInnerTexts();

  // The empty tab leads to the packs for the version of this instance.
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByRole("heading", { name: "Browse resource packs" }).waitFor();
  await expect.poll(() => line.innerText()).toBe("1 to 10 of 16");
  expect((await names()).slice(0, 4)).toEqual(["Stone and Timber", "True Ground", "Violet Night", "Part 1"]);
  await main.getByText(/^Vanilla-like · 16x · /).waitFor();
  await main.getByRole("searchbox", { name: "Search 16 resource packs on Modrinth" }).waitFor();
  expect(await filledActions(page)).toEqual([]);
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
  }
  await page.setViewportSize({ width: 1280, height: 800 });
  // Every filter is in view without scrolling.
  const [lastFilter, notice] = await Promise.all([
    main.locator(".ticks label").last().boundingBox(),
    page.getByText("Not an official Minecraft product").boundingBox(),
  ]);
  expect(lastFilter!.y + lastFilter!.height).toBeLessThanOrEqual(notice!.y);

  // The pages, the filters and the search.
  await button("Page 2").click();
  await expect.poll(() => line.innerText()).toBe("11 to 16 of 16");
  expect((await shown.last().boundingBox())!.height).toBeLessThan(30);
  await main.getByRole("checkbox", { name: "16x or less" }).check();
  await expect.poll(names).toEqual(["Stone and Timber", "Violet Night"]);
  await main.getByRole("checkbox", { name: "Themed" }).check();
  await expect.poll(names).toEqual(["Violet Night"]);
  await main.getByRole("checkbox", { name: "Themed" }).uncheck();
  await main.getByRole("checkbox", { name: "16x or less" }).uncheck();

  // One for another version says which, and comes all the same.
  await main.getByRole("searchbox").fill("library");
  await main.getByText("No resource pack for this game version fits. 1 that is made for another one does.").waitFor();
  await button("Show packs for other versions").click();
  const about = main.getByText(/^Newest is for 1\.0 · Vanilla-like · 32x · /);
  await about.waitFor();
  expect((await about.boundingBox())!.height).toBeLessThan(30);
  expect(await main.getByRole("checkbox", { name: "Packs for other versions too" }).isChecked()).toBe(true);
  const installed = (name: string) => main.locator(".rows .row").filter({ hasText: name }).getByText("Installed", { exact: true }).waitFor();
  await button("Install Old Library").click();
  await installed("Old Library");
  await main.getByRole("checkbox", { name: "Packs for other versions too" }).uncheck();
  await main.getByRole("searchbox").fill("");
  for (const name of ["Stone and Timber", "True Ground"]) {
    await button(`Install ${name}`).click();
    await installed(name);
  }

  // They are in this instance alone, and in its lockfile.
  expect(await files()).toEqual(["old-library.zip", "stone-and-timber.zip", "true-ground.zip"]);
  expect(await readFile(path.join(game, "resourcepacks", "true-ground.zip"))).toEqual(PACKS[1]!.jar);
  expect(await readdir(path.join(instances, "other", ".minecraft"))).toEqual([]);
  const lock = async () =>
    (JSON.parse(await readFile(path.join(instances, "pvp", "content.lock.json"), "utf8")) as { content: { kind: string; file: string }[] }).content;
  expect((await lock()).map(({ kind, file }) => `${kind} ${file}`)).toEqual(
    ["old-library", "stone-and-timber", "true-ground"].map((name) => `resourcepack resourcepacks/${name}.zip`),
  );

  // They are on, and the last one wins, as the screen says.
  await main.getByText("A new pack goes to the top of the list and is turned on.").waitFor();
  await main.getByRole("link", { name: "PvP" }).click();
  const places = () => main.locator(".packs-place").evaluateAll((all) => all.map((one) => `${one.textContent} ${one.closest("[role=row], tr")!.getAttribute("aria-label")}`));
  await expect.poll(places).toEqual(["1 True Ground", "2 Stone and Timber", "3 Old Library"]);

  // Those with a newer version say so, and one that the player had put there gets its name.
  for (const at of [0, 1]) PACKS[at]!.hasNewer = true;
  await writeFile(path.join(game, "resourcepacks", "night.zip"), PACKS[2]!.jar!);
  await writeFile(path.join(game, "resourcepacks", "mine.zip"), file("My own"));
  const others = '"file/mine.zip","file/night.zip","file/old-library.zip"';
  await writeFile(path.join(game, "options.txt"), `fov:0.5\nresourcePacks:["vanilla",${others},"file/true-ground.zip","file/stone-and-timber.zip"]\n`);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await button("More for Resource packs").click();
  await page.getByRole("menuitem", { name: "Check for updates now" }).click();
  await main.getByText("2 updates available.").waitFor();
  await row("mine").getByText("Added by hand").waitFor();
  await row("Violet Night").getByText("Up to date").waitFor();
  await row("Old Library").getByText("Up to date").waitFor();
  expect((await filledActions(page)).length).toBeLessThanOrEqual(1);
  await button("More for Resource packs").click();
  await page.getByRole("menuitemcheckbox", { name: "Show versions and formats" }).click();
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
  }
  await page.setViewportSize({ width: 1280, height: 800 });

  // One pack alone keeps its place in the game, also when the player has a copy of it, and then the rest.
  await copyFile(path.join(game, "resourcepacks", "true-ground.zip"), path.join(game, "resourcepacks", "true-ground - Copy.zip"));
  await button("More for True Ground").click();
  await page.getByRole("menuitem", { name: "Update this pack" }).click();
  await main.getByText("Updated: True Ground", { exact: true }).waitFor();
  await row("True Ground").getByText("True Ground, the second").waitFor();
  expect(await files()).toEqual(["mine.zip", "night.zip", "old-library.zip", "stone-and-timber.zip", "true-ground - Copy.zip", "true-ground-2.zip"]);
  const options = () => readFile(path.join(game, "options.txt"), "utf8");
  expect(await options()).toBe(`fov:0.5\nresourcePacks:["vanilla",${others},"true-ground-2.zip","file/true-ground-2.zip","file/stone-and-timber.zip"]\nincompatibleResourcePacks:["true-ground-2.zip"]\n`);
  await button("Update all").click();
  await main.getByText("Updated: Stone and Timber", { exact: true }).waitFor();
  await expect.poll(() => main.getByText("Update available").count()).toBe(0);
  expect(await options()).toContain('"file/stone-and-timber-2.zip"');
  await button("More for Resource packs").click();
  await page.getByRole("menuitem", { name: "Check for updates now" }).click();
  await main.getByText("No newer versions found.").waitFor();
  await app.finish();
});
