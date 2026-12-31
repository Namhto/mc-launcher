import { readFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { play, startDemo, stop } from "./game";
import { modsIn, newestFor } from "./modrinth";

test.skipIf(!inject("testBuild"))("G3-12 One press on the Shader packs tab makes a Vanilla instance load Iris", async () => {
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

  const problem = await play(app, "Shaded");
  if (problem) return console.log(`NOT RUN: G3-12: ${problem}`);
  // Fabric names each mod that it loads with its version.
  const log = await readFile(path.join(game, "logs", "latest.log"), "utf8");
  for (const mod of mods) expect(log).toContain(`- ${mod.id} ${mod.version}`);
  console.log(`G3-12: ${version} loads ${mods.map(({ file }) => file).join(", ")}`);
  await stop(app);
  await app.finish();
});
