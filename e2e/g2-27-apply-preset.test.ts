import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { contentOf, type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", needs: ["Glass"] },
  { name: "Glass", older: { game: "1.0", jar: Buffer.from("the Glass of before") } },
  { name: "Early Lamps", builds: [{ stage: "beta" }] },
  { name: "Late Lamps", builds: [{ game: "1.0" }] },
  { name: "Candles" },
  { name: "Torches" },
  { name: "Broken", isDamaged: true },
];
const entry = (name: string) => {
  const project = `mod${String(MODS.findIndex((mod) => mod.name === name)).padStart(5, "0")}`;
  return { source: "modrinth", project, slug: project };
};

test.skipIf(!inject("testBuild"))("G2-27 A preset is applied to an instance, all of it or nothing", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await mkdir(path.join(dataFolder, "instances", "plain"), { recursive: true });
  await writeFile(path.join(dataFolder, "instances", "plain", "instance.json"), JSON.stringify({ ...kept, name: "Plain", loader: null }));
  // One mod of the preset and one that nobody knows are there already.
  await writeFile(path.join(mods, "my candles.jar"), contentOf(MODS[4]!));
  await writeFile(path.join(mods, "mine.jar"), "my own mod");
  const presets = path.join(dataFolder, "presets");
  await mkdir(presets, { recursive: true });
  const save = (id: string, name: string, entries: string[]) =>
    writeFile(path.join(presets, `${id}.json`), JSON.stringify({ schema: 1, name, loader: "fabric", entries: entries.map(entry) }));
  await save("lights", "Lights", ["Lamps", "Early Lamps", "Late Lamps", "Candles"]);
  await save("damaged", "Not whole", ["Torches", "Broken"]);
  /** Every file of the instance that applying a preset can change, with what is in it. */
  const onDisk = async () => {
    const files = (await readdir(mods)).sort();
    const [instance, ...contents] = await Promise.all([path.join(folder, "instance.json"), ...files.map((file) => path.join(mods, file))].map((file) => readFile(file, "utf8")));
    return { files, contents, presets: (JSON.parse(instance!) as { presets?: string[] }).presets ?? [] };
  };
  /** Looks at the screen in every window. */
  const looks = async (what: string) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.form }), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[1]!);
  };
  const lines = () => main.getByRole("region", { name: "What will happen" }).locator(".row-name").allInnerTexts();
  const rows = () => main.getByRole("table").locator("tbody .row-name-short").allInnerTexts();
  await page.setViewportSize(WINDOWS[1]!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  // From here on the lockfile knows the mod that is there.
  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByRole("row", { name: "Candles" }).getByText("Up to date").waitFor();
  const before = await onDisk();

  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Lights", exact: true }).click();
  await main.getByRole("link", { name: "Apply to an instance" }).click();
  await main.getByRole("heading", { level: 1, name: "Apply Lights" }).waitFor();
  await expect.poll(lines).toEqual([
    "1 mod is ready",
    "Early Lamps has only a beta for 1.1",
    "1 library is added for you",
    "1 mod is there already",
    "1 mod is left out",
  ]);
  expect(await filledActions(page)).toEqual(["Install 3 mods"]);
  await looks("the plan");
  await main.getByText("All 5 entries").click();
  await expect.poll(rows).toEqual(["Lamps", "Early Lamps", "Late Lamps", "Candles", "Glass"]);
  await looks("the full list");

  // The decision about the beta counts at once, and can be taken back.
  await choose(main.getByRole("combobox", { name: "Early Lamps" }), "Skip it for now");
  await main.getByRole("button", { name: "Install 2 mods" }).waitFor();
  await choose(main.getByRole("combobox", { name: "Early Lamps" }), "Install the beta");
  await main.getByRole("button", { name: "Install 3 mods" }).waitFor();
  expect(await onDisk()).toEqual(before);

  // One press brings it all, and what was there is as it was.
  await main.getByRole("button", { name: "Install 3 mods" }).click();
  // When that was is said later. Now Go back stands beside what was just done.
  await main.getByText("Lights is applied").waitFor();
  expect(await main.getByText(/^Lights was applied on /).count()).toBe(0);
  await expect.poll(rows).toEqual(["Candles", "Early Lamps", "Glass", "Lamps", "mine.jar"]);
  const after = await onDisk();
  expect(after.files).toEqual(["early-lamps.jar", "glass.jar", "lamps.jar", "mine.jar", "my candles.jar"]);
  expect(after.presets).toEqual(["lights"]);

  // From the instance: a file that is not whole leaves everything as it was.
  await main.getByRole("button", { name: "More for Mods" }).click();
  await page.getByRole("menuitem", { name: "Apply a preset" }).click();
  await choose(main.getByRole("combobox", { name: "Preset" }), "Not whole");
  await expect.poll(lines).toEqual(["2 mods are ready"]);
  await looks("from the instance");
  await main.getByRole("button", { name: "Install 2 mods" }).click();
  await expect.poll(() => main.getByRole("alert").filter({ hasText: /\w/ }).count()).toBe(1);
  await main.getByRole("button", { name: "Install 2 mods" }).waitFor();
  await looks("a failure");
  expect(await onDisk()).toEqual(after);

  // Nobody knows what that file needs, so its libraries would stay.
  await rm(path.join(mods, "mine.jar"));
  const known = await onDisk();
  // A preset that has lost a mod takes it away with its library, and Go back brings both again.
  await save("lights", "Lights", ["Early Lamps", "Candles"]);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await choose(main.getByRole("combobox", { name: "Preset" }), "Lights");
  await expect.poll(lines).toEqual(["2 mods are there already", "2 mods go away"]);
  await main.getByRole("button", { name: "Apply" }).click();
  await main.getByText("Lights is applied").waitFor();
  await expect.poll(rows).toEqual(["Candles", "Early Lamps"]);
  await main.getByRole("link", { name: /^Settings/ }).click();
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByText(/^Lights was applied on /).waitFor();
  expect((await onDisk()).files).toEqual(["early-lamps.jar", "my candles.jar"]);
  await main.getByRole("button", { name: "Go back to the mods from before the preset" }).click();
  await expect.poll(rows).toEqual(["Candles", "Early Lamps", "Glass", "Lamps"]);
  await expect.poll(onDisk).toEqual(known);

  // A Vanilla instance gets Fabric with the mods, and going back takes it out again.
  await save("torch", "Torch", ["Torches"]);
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage Plain" }).click();
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByRole("link", { name: "Apply a preset" }).click();
  await choose(main.getByRole("combobox", { name: "Preset" }), "Torch");
  // A new instance is a way on from here too, and Cancel leads back to the same choice.
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByRole("link", { name: "Cancel" }).click();
  await expect.poll(() => main.getByRole("combobox", { name: "Preset" }).innerText()).toBe("Torch");
  await expect.poll(lines).toEqual(["Fabric is added", "1 mod is ready"]);
  await looks("a Vanilla instance");
  const plain = path.join(dataFolder, "instances", "plain", "instance.json");
  const itsLoader = async () => (JSON.parse(await readFile(plain, "utf8")) as { loader?: unknown }).loader ?? null;
  expect(await itsLoader()).toBeNull();
  await main.getByRole("button", { name: "Install 1 mod" }).click();
  await expect.poll(rows).toEqual(["Torches"]);
  expect(await itsLoader()).toEqual({ kind: "fabric", version: LOADER });
  await main.getByRole("button", { name: "Go back to the mods from before the preset" }).click();
  await main.getByRole("button", { name: "Add Fabric and choose mods" }).waitFor();
  expect(await itsLoader()).toBeNull();

  // A library for another version of the game gives way to the one that fits, and the plan says so.
  const itsMods = path.join(dataFolder, "instances", "plain", ".minecraft", "mods");
  await mkdir(itsMods, { recursive: true });
  await writeFile(path.join(itsMods, "old glass.jar"), MODS.find(({ name }) => name === "Glass")!.older!.jar);
  await save("lamp", "Lamp", ["Lamps"]);
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Lamp", exact: true }).click();
  await main.getByRole("link", { name: "Apply to an instance" }).click();
  await choose(main.getByRole("combobox", { name: "Apply to" }), /^Plain/);
  await expect.poll(lines).toEqual([
    "Fabric is added",
    "1 mod is ready",
    "The Glass that is here is for another game version and will be turned off.",
    "1 library is added for you",
  ]);
  await looks("an old library");
  await main.getByRole("button", { name: "Install 2 mods" }).click();
  await main.getByText("Lamp is applied").waitFor();
  expect((await readdir(itsMods)).sort()).toEqual(["glass.jar", "lamps.jar", "old glass.jar.disabled"]);
  // Go back turns it on again.
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByRole("button", { name: "Go back to the mods from before the preset" }).click();
  await expect.poll(async () => (await readdir(itsMods)).sort(), { timeout: 20_000 }).toEqual(["old glass.jar"]);

  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("listitem").filter({ hasText: "Lights" }).getByText("Modded", { exact: true }).filter({ visible: true }).waitFor();
  await app.finish();
});
