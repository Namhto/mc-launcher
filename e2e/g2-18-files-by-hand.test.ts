import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { contentOf, type Mod, modrinth } from "./modrinth";
import { aMod } from "./mods";
import { LOADER, mojang } from "./mojang";
import { frameProblems, WIDTHS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", downloads: 900, needs: ["Glass"], hasNewer: true },
  { name: "Glass", downloads: 800 },
  { name: "Candles", downloads: 500 },
];

test.skipIf(!inject("testBuild"))("G2-18 Files that the player puts into the mods folder are recognised", async () => {
  const source = modrinth(MODS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  const put = (file: string, name: string, isNewer = false) => writeFile(path.join(mods, file), contentOf(MODS.find((mod) => mod.name === name)!, isNewer));
  await put("My lamps.jar", "Lamps");
  await put("glass.jar.disabled", "Glass");
  await writeFile(path.join(mods, "own.jar"), aMod("Own lights", ">=0.1.0"));
  await writeFile(path.join(mods, "mine.jar"), "no mod at all");
  // Anybody can have written what a file says about itself.
  await writeFile(path.join(mods, "wide.jar"), aMod("W".repeat(70), ">=0.1.0", { id: "\u{fdfd}".repeat(70), version: "\u{fdfd}".repeat(70), description: "W".repeat(200) }));
  await page.setViewportSize({ width: 1280, height: 800 });
  const back = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await back();
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const lock = async () => {
    const all = JSON.parse(await readFile(path.join(folder, "content.lock.json"), "utf8")) as { content: { name: string; file: string; enabled: boolean; reason: { type: string } }[] };
    return all.content.map(({ name, file, enabled, reason }) => `${name}: ${file}, ${enabled ? "on" : "off"}, ${reason.type}`).sort();
  };

  // All of them are asked about at once. What Modrinth knows is like any other mod from then on.
  await main.getByRole("link", { name: "Manage Modded" }).click();
  await row("Lamps").getByText("Update available").waitFor();
  await row("Glass").getByText("Turned off", { exact: true }).waitFor();
  await row("Own lights").getByText("Added by hand", { exact: true }).waitFor();
  await row("mine.jar").getByText("Added by hand", { exact: true }).waitFor();
  expect(source.asked.filter(({ pathname }) => pathname.endsWith("/version_files")).length).toBe(1);
  expect(await lock()).toEqual(["Glass: mods/glass.jar, off, user", "Lamps: mods/My lamps.jar, on, user"]);
  // What the file says about itself is behind the menu.
  await main.getByRole("button", { name: "More for Mods" }).click();
  await page.getByRole("menuitemcheckbox", { name: "Show versions and sources" }).click();
  await row("Own lights").getByText("own.jar").filter({ visible: true }).waitFor();
  await main.getByRole("button", { name: "More for Own lights" }).click();
  await page.getByRole("menuitem", { name: "Details" }).click();
  const details = page.getByRole("dialog", { name: "Own lights" });
  for (const said of ["a-mod", "own.jar", "Added by hand"]) await details.getByText(said, { exact: true }).waitFor();
  await details.getByRole("button", { name: "Close" }).click();
  for (const size of [{ width: 1280, height: 800 }, { width: 960, height: 600 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }

  // The update brings the new file in the place of the player's, and turns on what it needs.
  await main.getByRole("button", { name: "More for Lamps" }).click();
  await page.getByRole("menuitem", { name: "Update this mod" }).click();
  await row("Lamps").getByText("Up to date").waitFor();
  expect((await readdir(mods)).sort()).toEqual(["glass.jar", "lamps-2.jar", "mine.jar", "own.jar", "wide.jar"]);

  // One that comes while the tab is open is there when the player comes back, also as a build of a mod that was there.
  await put("candles.jar", "Candles");
  await rm(path.join(mods, "glass.jar"));
  await put("glass-new.jar", "Glass", true);
  await back();
  await row("Candles").getByText("Up to date").waitFor();
  await row("Glass").getByText("Up to date").waitFor();
  expect(await lock()).toEqual(["Candles: mods/candles.jar, on, user", "Glass: mods/glass-new.jar, on, user", "Lamps: mods/lamps-2.jar, on, user"]);
  // Add mods knows them as well.
  await main.getByRole("link", { name: "Add mods" }).click();
  await main.getByRole("checkbox", { name: "Not already installed" }).uncheck();
  await main.locator(".rows .row").filter({ hasText: "Candles" }).first().getByText("Installed").waitFor();
  await app.finish();
});
