import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { aMod, archive } from "./mods";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

const file = (description: string) => archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { pack_format: 1, description } }))]]);
const light = (name: string) => archive([["shaders/final.fsh", Buffer.from(name)]]);
const LONG = "W".repeat(90);
const THINGS: Mod[] = [
  { name: "Iris Shaders", id: "YL57xq9U", needs: ["Sodium"], jar: aMod("Iris", ">=0.15.0", { id: "iris" }) },
  { name: "Sodium", jar: aMod("Sodium", ">=0.15.0", { id: "sodium" }) },
  { name: "Fancy", kind: "resourcepack", jar: file("Fancy") },
  { name: "Old Library", kind: "resourcepack", jar: file("Old Library"), builds: [{ game: "1.0" }] },
  { name: LONG, kind: "resourcepack", jar: file("Wide") },
  { name: "Haze", kind: "shader", jar: light("haze") },
  { name: "Mist", kind: "shader", jar: light("mist") },
];

test.skipIf(!inject("testBuild"))("G3-14 A preset brings resource packs and shader packs, and Iris with them", async () => {
  const server = await mojang(modrinth(THINGS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "pvp");
  const game = path.join(folder, ".minecraft");
  await mkdir(path.join(game, "resourcepacks"), { recursive: true });
  await writeFile(path.join(game, "resourcepacks", "Own.zip"), file("Own"));
  await writeFile(path.join(game, "options.txt"), 'resourcePacks:["vanilla","file/Own.zip"]\n');
  await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name: "PvP", game: { version: "1.1", type: "release" } }));
  const presets = path.join(dataFolder, "presets");
  await mkdir(presets, { recursive: true });
  await writeFile(path.join(presets, "looks.json"), JSON.stringify({ schema: 1, name: "Looks", loader: "fabric", entries: [] }));
  const looks = async (what: string, width: number = WIDTHS.list) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width }), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
  };
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  const cells = () => main.getByRole("table").locator("tbody tr").evaluateAll((rows) => rows.map((row) => [...row.children].slice(0, -1).map((cell) => [...[...cell.querySelectorAll("[role=img][aria-label]")].map((sign) => sign.getAttribute("aria-label")), cell.textContent].filter(Boolean).join(" "))));
  const lines = () => main.getByRole("region", { name: "What will happen" }).locator(".row-name").allInnerTexts();
  const places = () => main.locator(".packs-place").evaluateAll((all) => all.map((one) => `${one.textContent} ${one.closest("tr")!.getAttribute("aria-label")}`));
  await page.setViewportSize({ width: 1280, height: 800 });

  // Packs of any version go into the preset, the newest to the top.
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Looks", exact: true }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();
  await main.getByText("No resource packs in this preset yet.").waitFor();
  expect(await filledActions(page)).toEqual(["Browse packs"]);
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByText("Any pack, whatever the game version.").waitFor();
  for (const name of [LONG, "Fancy", "Old Library"]) await button(`Add ${name}`).click();
  await expect.poll(() => main.getByText("Added", { exact: true }).count()).toBe(3);
  await looks("browse");
  await main.getByRole("link", { name: "Looks", exact: true }).click();
  // The table says which version the newest build of a pack is for.
  await expect.poll(cells).toEqual([["1", "Old Library", "For 1.0"], ["2", "Fancy", "Ready"], ["3", LONG, "Ready"]]);
  await looks("resource packs");
  // The buttons above the table stand together, at the end of the line.
  const [more, browse, table] = await Promise.all([button("More for Resource packs"), main.getByRole("link", { name: "Browse packs" }), main.locator(".rows")].map((one) => one.boundingBox()));
  expect(browse!.x - (more!.x + more!.width)).toBeLessThanOrEqual(16);
  expect(Math.abs(browse!.x + browse!.width - (table!.x + table!.width))).toBeLessThanOrEqual(2);
  expect(await filledActions(page)).toEqual(["Apply to an instance"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);
  // The order is changed by a button, or by the arrow keys on it.
  await button("Move Old Library down").focus();
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await cells()).map((row) => row[1])).toEqual(["Fancy", "Old Library", LONG]);
  await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("Move Old Library down");

  await main.getByRole("link", { name: "Shader packs" }).click();
  await main.getByRole("link", { name: "Browse packs" }).click();
  for (const name of ["Haze", "Mist"]) await button(`Add ${name}`).click();
  await expect.poll(() => main.getByText("Added", { exact: true }).count()).toBe(2);
  await main.getByRole("link", { name: "Looks", exact: true }).click();
  await expect.poll(cells).toEqual([["1", "HazeWill be in use", "Ready"], ["2", "Mist", "Ready"]]);
  await looks("shader packs");
  const kept = JSON.parse(await readFile(path.join(presets, "looks.json"), "utf8")) as { entries: { kind: string; slug: string }[] };
  expect(kept.entries.map(({ kind }) => kind)).toEqual(["resourcepack", "resourcepack", "resourcepack", "shaderpack", "shaderpack"]);

  // The plan names the pack for another version and offers Iris. Each can be left out.
  await main.getByRole("link", { name: "Apply to an instance" }).click();
  await expect.poll(lines).toEqual(["Fabric is added", "Shader packs need the mod Iris", "1 library is added for you", "4 packs are ready", "Old Library has no build for 1.1", "The resource packs go above the others of this instance", "Haze becomes the shader pack in use"]);
  await looks("the plan", WIDTHS.form);
  await button("Install 7 files").waitFor();
  await choose(main.getByRole("combobox", { name: "Iris" }), "Skip it for now");
  await button("Install 5 packs").waitFor();
  await main.getByText("Haze is the shader pack in use once Iris is there").waitFor();
  await choose(main.getByRole("combobox", { name: "Iris" }), "Add Iris");
  await choose(main.getByRole("combobox", { name: "Old Library" }), "Skip it for now");
  await button("Install 6 files").waitFor();
  await choose(main.getByRole("combobox", { name: "Old Library" }), "Install it");
  await button("Install 7 files").click();

  // The packs are on, in the order of the preset and above the player's own.
  await main.getByText("Looks is applied").waitFor();
  await main.getByRole("heading", { level: 1, name: "PvP" }).waitFor();
  await expect.poll(places).toEqual(["1 Fancy", "2 Old Library", `3 ${LONG}`, "4 Own"]);
  await main.getByRole("link", { name: /^Shader packs/ }).click();
  await main.getByRole("switch", { name: "Haze", checked: true }).waitFor();
  await main.getByRole("switch", { name: "Mist", checked: false }).waitFor();
  expect(await main.getByText("Waits for Iris").count()).toBe(0);
  expect((await readdir(path.join(game, "mods"))).sort()).toEqual(["iris-shaders.jar", "sodium.jar"]);
  expect(JSON.parse(await readFile(path.join(folder, "instance.json"), "utf8"))).toMatchObject({ loader: { version: LOADER }, presets: ["looks"] });

  // Its packs go along into a preset of its own when the player wants them.
  await main.getByRole("link", { name: /^Mods/ }).click();
  await button("More for Mods").click();
  await page.getByRole("menuitem", { name: "Save these mods as a preset" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("checkbox", { name: /^Take its 5 packs along/ }).check();
  await looks("the question");
  await dialog.getByRole("textbox").fill("From PvP");
  await dialog.getByRole("button", { name: "Save" }).click();
  await main.getByRole("heading", { level: 1, name: "From PvP" }).waitFor();
  await main.getByRole("link", { name: /^Resource packs/ }).click();
  await expect.poll(async () => (await cells()).map((row) => row[1])).toEqual(["Fancy", "Old Library", LONG]);

  // Going back takes out the mods that came for the shader packs. The packs stay.
  await page.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("link", { name: /^Mods/ }).click();
  await button("Go back to the mods from before the preset").click();
  await expect.poll(() => readdir(path.join(game, "mods"))).toEqual([]);
  expect((await readdir(path.join(game, "shaderpacks"))).length).toBe(2);

  // With instances of more versions the columns are narrow, and still no word is broken.
  for (const version of ["1.0", "0.9", "0.8"]) {
    await mkdir(path.join(dataFolder, "instances", `on-${version}`), { recursive: true });
    await writeFile(path.join(dataFolder, "instances", `on-${version}`, "instance.json"), JSON.stringify({ schema: 1, name: version, game: { version, type: "release" } }));
  }
  const gone = { source: "modrinth", project: "AAAAgone", slug: "gone", kind: "resourcepack" };
  await writeFile(path.join(presets, "wide.json"), JSON.stringify({ schema: 1, name: "Wide", loader: "fabric", entries: [kept.entries[0], gone] }));
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Wide", exact: true }).click();
  await expect.poll(cells).toEqual([["1", "Fancy", "Ready", "For 1.1", "For 1.1"], ["2", "gone", ...Array.from({ length: 3 }, () => "Not on Modrinth")]]);
  await looks("three versions");

  // Resource packs alone need nothing, so a new Vanilla instance has them at once.
  await writeFile(path.join(presets, "plain.json"), JSON.stringify({ schema: 1, name: "Plain", loader: "fabric", entries: [kept.entries[0]] }));
  await main.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Plain", exact: true }).click();
  // It opens where there is something to see.
  await expect.poll(cells).toEqual([["1", "Fancy", "Ready", "For 1.1", "For 1.1"]]);
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByText("For 1.1: 1 pack is ready.").waitFor();
  expect(await main.getByRole("radio", { name: /^Vanilla/ }).isChecked()).toBe(true);
  await looks("a new instance", WIDTHS.form);
  await main.getByRole("textbox", { name: "Name", exact: true }).fill("Plain one");
  await button("Create instance").click();
  await main.getByRole("heading", { level: 1, name: "Plain one" }).waitFor();
  await main.getByText("Plain is applied").waitFor();
  await expect.poll(places).toEqual(["1 Fancy"]);
  await app.finish();
});
