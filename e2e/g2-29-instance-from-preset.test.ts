import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", needs: ["Glass"] },
  { name: "Glass" },
  { name: "Early Lamps", builds: [{ stage: "beta" }] },
  { name: "Late Lamps", builds: [{ game: "1.0" }] },
  { name: "Fire", against: ["Ice"] },
  { name: "Ice" },
];
const entry = (name: string) => {
  const project = `mod${String(MODS.findIndex((mod) => mod.name === name)).padStart(5, "0")}`;
  return { source: "modrinth", project, slug: project };
};

test.skipIf(!inject("testBuild"))("G2-29 A new instance begins with a preset", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const presets = path.join(dataFolder, "presets");
  await mkdir(presets, { recursive: true });
  const kept = { schema: 1, name: "Lights", loader: "fabric", entries: ["Lamps", "Early Lamps", "Late Lamps"].map(entry) };
  await writeFile(path.join(presets, "lights.json"), JSON.stringify(kept));
  await writeFile(path.join(presets, "quarrel.json"), JSON.stringify({ ...kept, name: "Quarrel", entries: [entry("Fire"), entry("Ice")] }));
  await writeFile(path.join(presets, "ready.json"), JSON.stringify({ ...kept, name: "Ready", entries: [entry("Lamps")] }));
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

  // Without an instance for its mods the way leads to a new one, and the preset goes along.
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Lights", exact: true }).click();
  await main.getByRole("link", { name: "Apply to an instance" }).click();
  await main.getByRole("link", { name: "New instance" }).click();
  const preset = main.getByRole("combobox", { name: "Preset to start from" });
  await expect.poll(() => preset.innerText()).toBe("Lights, 3 mods");
  await main.getByText("For 1.1: 1 is ready, 1 is a beta, 1 is not there yet. After Create you see all of it before it is installed.").waitFor();
  await main.getByText("Will download Minecraft 1.1, Fabric, the Java it needs and 3 mods.").waitFor();
  expect(await filledActions(page)).toEqual(["Create instance"]);
  await looks("a preset");
  await main.getByText("All 4 entries").click();
  await expect.poll(rows).toEqual(["Lamps", "Early Lamps", "Late Lamps", "Glass"]);
  await looks("its mods");
  await main.getByText("All 4 entries").click();
  await choose(preset, "No preset");
  await main.getByText("Will download Minecraft 1.1, Fabric and the Java it needs.").waitFor();
  // In the smallest window the line would be below the edge.
  await page.setViewportSize(WINDOWS[0]!);
  await choose(preset, "Lights, 3 mods");
  const line = main.getByText(/^For 1\.1: 1 is ready/);
  await line.waitFor();
  const [said, foot] = await Promise.all([line.boundingBox(), main.locator(".form-foot").boundingBox()]);
  expect(said!.y + said!.height).toBeLessThanOrEqual(foot!.y);
  await page.setViewportSize(WINDOWS[1]!);
  await main.getByRole("button", { name: "Create instance" }).click();

  // The review opens for the new instance. Nothing of the preset is there before Install, also when the game is.
  await main.getByRole("heading", { level: 1, name: "Apply Lights" }).waitFor();
  expect(await main.getByRole("combobox", { name: "Apply to" }).innerText()).toBe("Fabric 1.1");
  await expect.poll(lines).toEqual(["1 mod is ready", "Early Lamps has only a beta for 1.1", "1 library is added for you", "1 mod is left out"]);
  await looks("the review");
  const folder = path.join(dataFolder, "instances", "fabric-1-1");
  const instance = async () => JSON.parse(await readFile(path.join(folder, "instance.json"), "utf8")) as { presets?: string[] };
  const versions = path.join(dataFolder, "shared", "versions");
  await expect.poll(() => readdir(versions).then((all) => all.length, () => 0), { timeout: 20_000 }).toBe(2);
  expect((await instance()).presets ?? []).toEqual([]);

  await choose(main.getByRole("combobox", { name: "Early Lamps" }), "Skip it for now");
  await main.getByRole("button", { name: "Install 2 mods" }).click();
  await main.getByText("Lights is applied").waitFor();
  await expect.poll(rows).toEqual(["Glass", "Lamps"]);
  expect((await readdir(path.join(folder, ".minecraft", "mods"))).sort()).toEqual(["glass.jar", "lamps.jar"]);
  expect(await instance()).toMatchObject({ name: "Fabric 1.1", loader: { kind: "fabric", version: LOADER }, presets: ["lights"] });
  await main.getByRole("button", { name: "Play Fabric 1.1" }).waitFor();

  // From a preset with nothing to decide it is one press, and Cancel leads back to the preset.
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Ready", exact: true }).click();
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByRole("link", { name: "Cancel" }).click();
  await main.getByRole("heading", { level: 1, name: "Ready" }).waitFor();
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByText("For 1.1: 1 is ready.").waitFor();
  await main.getByRole("textbox", { name: "Name", exact: true }).fill("At once");
  await main.getByRole("button", { name: "Create instance" }).click();
  await main.getByRole("heading", { level: 1, name: "At once" }).waitFor();
  await expect.poll(rows, { timeout: 20_000 }).toEqual(["Glass", "Lamps"]);
  await main.getByText("Ready is applied").waitFor();

  // Mods that do not work together are not installed without a word.
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Quarrel", exact: true }).click();
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByText(/^For 1\.1: 2 are ready\./).waitFor();
  await main.getByRole("textbox", { name: "Name", exact: true }).fill("Quarrel");
  await main.getByRole("button", { name: "Create instance" }).click();
  await main.getByRole("heading", { level: 1, name: "Apply Quarrel" }).waitFor();
  await main.getByText(/Fire and Ice|Ice and Fire/).waitFor();
  expect(await readdir(path.join(dataFolder, "instances", "quarrel", ".minecraft"))).toEqual([]);
  await main.getByRole("link", { name: "Cancel" }).click();
  await main.getByRole("heading", { level: 1, name: "Quarrel" }).waitFor();

  // In New instance itself the presets are there from the start, and one with mods chooses Modded.
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "New instance" }).click();
  const modded = main.getByRole("radio", { name: /^Modded/ });
  await preset.waitFor();
  expect(await modded.isChecked()).toBe(false);
  await looks("without a preset");
  await choose(preset, "Ready, 1 mod");
  expect(await modded.isChecked()).toBe(true);
  await main.getByRole("radio", { name: /^Vanilla/ }).check();
  expect(await preset.innerText()).toBe("No preset");
  // Mojang has a version that Fabric does not support.
  await main.getByRole("radio", { name: /^Another version/ }).check();
  await main.getByRole("radio", { name: /^1\.0\b/ }).check();
  await main.getByText("Fabric does not support 1.0. A preset with mods needs it.").waitFor();
  await preset.click();
  await expect.poll(() => page.getByRole("option", { name: "Ready, 1 mod" }).getAttribute("aria-disabled")).toBe("true");
  await page.keyboard.press("Escape");
  await looks("a version without Fabric");

  // With mods and no preset the next thing is to choose them.
  await main.getByRole("radio", { name: /^Latest release/ }).check();
  await modded.check();
  await main.getByRole("textbox", { name: "Name", exact: true }).fill("Empty");
  await main.getByRole("button", { name: "Create instance" }).click();
  await main.getByRole("heading", { level: 1, name: /^Add mods/ }).waitFor();
  await app.finish();
});
