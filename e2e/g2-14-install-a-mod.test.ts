import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { contentOf, type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, WIDTHS } from "./screen-rules";

/** The mods in the order of their downloads. */
const MODS: Mod[] = [
  { name: "Lamps", category: "decoration", downloads: 900, needs: ["Glass", "Wires"] },
  { name: "Glass", category: "library", downloads: 800, needs: ["Base"] },
  { name: "Base", category: "library", downloads: 700 },
  { name: "Wires", category: "library", downloads: 600 },
  { name: "Candles", category: "decoration", downloads: 500, needs: ["Base"], against: ["Torches"] },
  { name: "Torches", category: "decoration", downloads: 400 },
  { name: "Broken", category: "decoration", downloads: 300, needs: ["Paper"], isDamaged: true },
  { name: "Paper", category: "library", downloads: 200 },
];

test.skipIf(!inject("testBuild"))("G2-14 A mod comes with the mods it needs", async () => {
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
  // One library is there and turned off, under a name of the player's. One file is no mod that Modrinth knows.
  const named = (name: string) => contentOf(MODS.find((mod) => mod.name === name)!);
  await writeFile(path.join(mods, "my wires.jar.disabled"), named("Wires"));
  await writeFile(path.join(mods, "torches.jar"), named("Torches"));
  await writeFile(path.join(mods, "mine.jar"), "my own mod");
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByRole("button", { name: "More", exact: true }).click();
  await main.getByRole("menuitem", { name: "Add mods" }).click();
  const row = (name: string) => main.locator(".rows .row").filter({ has: page.locator(".row-name", { hasText: new RegExp(`^${name}$`) }) });
  const install = (name: string) => main.getByRole("button", { name: `Install ${name}` });
  const files = async () => (await readdir(mods)).sort();

  // One press brings the whole chain, and uses again what is there.
  await install("Lamps").waitFor();
  expect(await main.getByRole("button", { name: /^Install / }).count()).toBe(MODS.length);
  expect(await filledActions(page)).toEqual([]);
  await main.getByText("Install picks the right build and adds the libraries it needs.").waitFor();
  const before = await row("Glass").boundingBox();
  await install("Lamps").click();
  await row("Lamps").getByText("Installed").waitFor();
  await row("Lamps").getByText("Comes with Glass, Base · Turned on again: Wires").waitFor();
  expect(await row("Glass").boundingBox()).toEqual(before);
  expect(await page.getByRole("dialog").count()).toBe(0);
  expect(await files()).toEqual(["base.jar", "glass.jar", "lamps.jar", "mine.jar", "my wires.jar", "torches.jar"]);
  expect(await readFile(path.join(mods, "glass.jar"), "utf8")).toBe(named("Glass"));
  expect(await readFile(path.join(mods, "mine.jar"), "utf8")).toBe("my own mod");
  expect(source.asked.filter(({ pathname }) => pathname.includes("/files/"))).toHaveLength(3);

  // What came along is there.
  await page.setViewportSize({ width: 960, height: 600 });
  await install("Base").click();
  await row("Base").getByText("Installed").waitFor();

  // Two mods that do not go together are for the player to decide.
  await install("Candles").click();
  const question = page.getByRole("dialog", { name: "Install Candles all the same?" });
  await question.getByText("Candles and Torches do not work together. The game may not start with both.").waitFor();
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  await question.getByRole("button", { name: "Cancel" }).click();
  await install("Candles").waitFor();
  expect(await files()).not.toContain("candles.jar");
  await install("Candles").click();
  await question.getByRole("button", { name: "Install anyway" }).click();
  await row("Candles").getByText("Installed").waitFor();
  expect(await files()).toContain("candles.jar");
  expect(source.asked.filter(({ pathname }) => pathname.includes("/files/"))).toHaveLength(4);

  // A damaged file keeps all of them out, and the row says so.
  const good = await files();
  await install("Broken").click();
  await row("Broken").getByText(/Nothing was added\.$/).waitFor({ timeout: 30_000 });
  await install("Broken").waitFor();
  expect(await files()).toEqual(good);
  expect(await readdir(path.join(dataFolder, "cache", "mods"))).toEqual([]);
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);

  // What came of a mod stays in its row when its task leaves the tray.
  const damaged = () => source.asked.filter(({ pathname }) => pathname.endsWith(`/files/mod0000${MODS.findIndex(({ name }) => name === "Broken")}.jar`)).length;
  const tries = damaged();
  await page.getByRole("button", { name: /^Tasks/ }).click();
  const tray = page.getByRole("region", { name: "Tasks" });
  await tray.getByRole("button", { name: "Clear finished" }).click();
  await tray.getByRole("button", { name: /^Dismiss .*Broken/ }).click();
  await expect.poll(() => tray.count()).toBe(0);
  for (const name of ["Lamps", "Base", "Candles"]) await row(name).getByText("Installed").waitFor();
  await install("Broken").click();
  await expect.poll(damaged, { timeout: 30_000 }).toBeGreaterThan(tries);
  await row("Broken").getByText(/Nothing was added\.$/).waitFor({ timeout: 30_000 });
  await install("Broken").waitFor();
  expect(await files()).toEqual(good);

  // The instance has them, and a mod that failed does not stand for its game.
  await main.getByRole("link", { name: "Modded" }).click();
  await main.getByRole("heading", { name: "Modded" }).waitFor();
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByText(/7 mods/).waitFor();
  expect(await main.getByText(/did not finish/).count()).toBe(0);
  await app.finish();
});
