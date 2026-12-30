import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "../app";
import { fabricsLoader } from "./game";
import { modsIn, newestFor } from "./modrinth";

const VERSIONS = { older: "1.20.1", newer: "1.21.11" };

/** The numbers of Modrinth for four mods that have builds for both, and the names that the mods give themselves. */
const PRESET = { AANobbMI: "sodium", gvQqBUqZ: "lithium", mOgUt4GM: "modmenu", YL57xq9U: "iris" };

test.skipIf(!inject("testBuild"))("G2-2 One preset gives two game versions their own builds of every mod", async () => {
  const found = await Promise.all([fabricsLoader(), newestFor("iris")]).catch((error: unknown) => {
    console.log(`NOT RUN: G2-2: ${String(error)}`);
  });
  if (!found) return;
  const app = await startApp(inject("executable"));
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folderOf = (id: string) => path.join(dataFolder, "instances", id);
  for (const [id, version] of Object.entries(VERSIONS)) {
    await mkdir(folderOf(id), { recursive: true });
    const content = { schema: 1, name: id, game: { version, type: "release" }, loader: { kind: "fabric", version: found[0] } };
    await writeFile(path.join(folderOf(id), "instance.json"), JSON.stringify(content));
  }
  const entries = Object.keys(PRESET).map((project) => ({ source: "modrinth", project }));
  await mkdir(path.join(dataFolder, "presets"), { recursive: true });
  await writeFile(path.join(dataFolder, "presets", "four.json"), JSON.stringify({ schema: 1, name: "Four", loader: "fabric", entries }));
  // The launcher reads the folders again when its window comes to the front.
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  const buildsFor = async (id: string) => {
    await page.evaluate((id) => void (window.location.hash = `#/instance/${id}/mods`), id);
    await main.getByRole("button", { name: "More for Mods" }).click();
    await page.getByRole("menuitem", { name: "Apply a preset" }).click();
    await main.getByRole("button", { name: /^Install \d+ mods?$/ }).click({ timeout: 60_000 });
    await main.getByText("Four is applied.").waitFor({ timeout: 180_000 });
    const mods = await modsIn(path.join(folderOf(id), ".minecraft", "mods"));
    console.log(`G2-2: ${id} has ${mods.map(({ file }) => file).join(", ")}`);
    return new Map(mods.map(({ id, version }) => [id, version]));
  };
  const older = await buildsFor("older");
  const newer = await buildsFor("newer");
  for (const mod of Object.values(PRESET)) {
    expect(older.get(mod), mod).toBeDefined();
    expect(newer.get(mod), mod).toBeDefined();
    expect(older.get(mod), mod).not.toBe(newer.get(mod));
  }
  // One of the four needs it there, and it is not in the preset.
  expect(newer.get("fabric-api")).toBeDefined();
  await app.finish();
});
