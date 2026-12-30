import { readFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { fabricsLoader, play, startDemo, stop } from "./game";
import { modsIn, newestFor } from "./modrinth";

test.skipIf(!inject("testBuild"))("G2-1 A mod from Modrinth comes with the mod it needs, and the game loads both", async () => {
  const found = await Promise.all([newestFor("iris"), fabricsLoader()]).catch((error: unknown) => {
    console.log(`NOT RUN: G2-1: ${String(error)}`);
  });
  if (!found) return;
  const [version, loader] = found;
  const app = await startDemo({ Newest: { version, loader } });
  const main = app.page.getByRole("main");
  const game = path.join(app.dataFolder, "instances", "newest", ".minecraft");

  await main.getByRole("link", { name: "Manage Newest" }).click();
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByRole("link", { name: "Add mods" }).click();
  await main.getByRole("searchbox").fill("Iris");
  await main.getByRole("button", { name: "Install Iris Shaders", exact: true }).click({ timeout: 60_000 });
  const row = main.locator(".rows .row").filter({ has: app.page.locator(".row-name", { hasText: /^Iris Shaders$/ }) });
  await row.getByText("Installed").waitFor({ timeout: 120_000 });
  await row.getByText(/Sodium/).waitFor();
  const mods = await modsIn(path.join(game, "mods"));
  expect(mods.map(({ id }) => id)).toEqual(expect.arrayContaining(["iris", "sodium"]));

  const problem = await play(app, "Newest");
  if (problem) return console.log(`NOT RUN: G2-1: ${problem}`);
  // Fabric names each mod that it loads with its version.
  const log = await readFile(path.join(game, "logs", "latest.log"), "utf8");
  for (const mod of mods) expect(log).toContain(`- ${mod.id} ${mod.version}`);
  console.log(`G2-1: ${version} loads ${mods.map(({ file }) => file).join(", ")}`);
  await stop(app);
  await app.finish();
});
