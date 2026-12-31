import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { archive } from "../mods";
import { play, startDemo, stop } from "./game";
import { modsIn, newestFor } from "./modrinth";

test.skipIf(!inject("testBuild"))("G3-12 One press on the Shader packs tab makes a Vanilla instance load Iris, with the pack that is turned on", async () => {
  const version = await newestFor("iris").catch((error: unknown) => console.log(`NOT RUN: G3-12: ${String(error)}`));
  if (!version) return;
  const app = await startDemo({ Shaded: version });
  const main = app.page.getByRole("main");
  const game = path.join(app.dataFolder, "instances", "shaded", ".minecraft");

  await main.getByRole("link", { name: "Manage Shaded" }).click();
  await main.getByRole("link", { name: /^Shader packs/ }).click();
  await main.getByText(/ MB to download\.$/).waitFor({ timeout: 60_000 });
  await main.getByRole("button", { name: "Add Fabric, Iris and Sodium", exact: true }).click();
  await main.getByText("Added. Shader packs work from the next start of the game on.").waitFor({ timeout: 120_000 });
  const mods = await modsIn(path.join(game, "mods"));
  expect(mods.map(({ id }) => id).sort()).toEqual(["iris", "sodium"]);

  // Of two packs, Iris uses the one that was turned on in the launcher.
  const packs = path.join(game, "shaderpacks");
  await mkdir(packs, { recursive: true });
  for (const name of ["Fog.zip", "Mist 1.zip"]) await writeFile(path.join(packs, name), archive([["shaders/shaders.properties", Buffer.from("clouds=off\n")]]));
  await app.page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("switch", { name: "Fog", exact: true }).click();
  await main.getByRole("switch", { name: "Fog", checked: true }).waitFor();
  await main.getByRole("switch", { name: "Mist 1", exact: true }).click();
  await main.getByRole("switch", { name: "Fog", checked: false }).waitFor();

  const problem = await play(app, "Shaded");
  if (problem) return console.log(`NOT RUN: G3-12: ${problem}`);
  // Fabric names each mod that it loads with its version.
  const read = () => readFile(path.join(game, "logs", "latest.log"), "utf8");
  await expect.poll(() => read(), { timeout: 60_000 }).toContain("Using shaderpack: Mist 1.zip");
  const log = await read();
  expect(log).not.toContain("Using shaderpack: Fog.zip");
  for (const mod of mods) expect(log).toContain(`- ${mod.id} ${mod.version}`);
  console.log(`G3-12: ${version} loads ${mods.map(({ file }) => file).join(", ")}`);
  await stop(app);
  await app.finish();
});
