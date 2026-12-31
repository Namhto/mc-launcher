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
  { name: "Fog", category: "decoration", downloads: 100, needs: ["Mist"] },
  { name: "Mist", category: "library", downloads: 50, older: { game: "1.0", jar: Buffer.from("the Mist of before") } },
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
  // Those that Modrinth knows are in the lockfile from here on.
  for (const name of ["Wires", "Torches"]) await main.getByRole("row", { name, exact: true }).getByText(name === "Wires" ? "Turned off" : "Up to date").waitFor();
  await main.getByRole("link", { name: "Add mods" }).click();
  const row = (name: string) => main.locator(".rows .row").filter({ has: page.locator(".row-name", { hasText: new RegExp(`^${name}$`) }) });
  const install = (name: string) => main.getByRole("button", { name: `Install ${name}` });
  const files = async () => (await readdir(mods)).sort();

  // One press brings the whole chain, and uses again what is there.
  await install("Lamps").waitFor();
  const onlyNew = main.getByRole("checkbox", { name: "Not already installed" });
  expect(await onlyNew.isChecked()).toBe(true);
  expect(await main.locator(".rows .row").count()).toBe(MODS.length - 2);
  // What is there is in the list when the player wants it, and says so, on or off.
  await onlyNew.uncheck();
  for (const name of ["Wires", "Torches"]) await row(name).getByText("Installed").waitFor();
  expect(await main.getByRole("button", { name: /^Install / }).count()).toBe(MODS.length - 2);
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

  // What came along is there, and the lockfile says why.
  await page.setViewportSize({ width: 960, height: 600 });
  for (const name of ["Glass", "Base"]) await row(name).getByText("Installed").waitFor();
  const locked = async () => {
    const lock = JSON.parse(await readFile(path.join(folder, "content.lock.json"), "utf8")) as { schema: number; content: Record<string, unknown>[] };
    return lock.content.map(({ name, file, reason, enabled }) => ({ name, file, reason, enabled }));
  };
  const idOf = (name: string) => `mod${String(MODS.findIndex((mod) => mod.name === name)).padStart(5, "0")}`;
  const listed = await locked();
  expect(listed).toHaveLength(5);
  expect(listed).toEqual(
    expect.arrayContaining([
      { name: "Lamps", file: "mods/lamps.jar", reason: { type: "user" }, enabled: true },
      { name: "Glass", file: "mods/glass.jar", reason: { type: "dependency", id: idOf("Lamps") }, enabled: true },
      { name: "Base", file: "mods/base.jar", reason: { type: "dependency", id: idOf("Glass") }, enabled: true },
      { name: "Wires", file: "mods/my wires.jar", reason: { type: "user" }, enabled: true },
      { name: "Torches", file: "mods/torches.jar", reason: { type: "user" }, enabled: true },
    ]),
  );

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
  const goodLock = await locked();
  await install("Broken").click();
  await row("Broken").getByText(/Nothing was added\.$/).waitFor({ timeout: 30_000 });
  await install("Broken").waitFor();
  expect(await files()).toEqual(good);
  expect(await locked()).toEqual(goodLock);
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

  // The word looks the same whether the mod was there or came just now.
  const looksOf = async (name: string) =>
    row(name)
      .locator(".mod-installed")
      .evaluate((mark) => [getComputedStyle(mark).color, getComputedStyle(mark).fontSize]);
  expect(await looksOf("Torches")).toEqual(await looksOf("Lamps"));

  // They are out of the way when the screen opens anew.
  await main.getByRole("link", { name: "Modded" }).click();
  await main.getByRole("heading", { name: "Modded" }).waitFor();
  await main.getByRole("link", { name: "Add mods" }).click();
  await install("Paper").waitFor();
  expect(await main.locator(".rows .row-name").allInnerTexts()).toEqual(["Broken", "Paper", "Fog", "Mist"]);
  // Whoever looks for one of them reads that it is there.
  await main.getByRole("searchbox").fill("lamps");
  await main.getByText("1 mod that fits is installed already.").waitFor();
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  await main.getByRole("button", { name: "Show installed mods" }).click();
  await row("Lamps").getByText("Installed").waitFor();
  expect(await onlyNew.isChecked()).toBe(false);
  await main.getByRole("searchbox").fill("");
  for (const name of ["Lamps", "Glass", "Base", "Wires", "Candles", "Torches"]) await row(name).getByText("Installed").waitFor();
  for (const name of ["Broken", "Paper", "Fog", "Mist"]) await install(name).waitFor();
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);

  // The instance has them, and a mod that failed does not stand for its game.
  await main.getByRole("link", { name: "Modded" }).click();
  await main.getByRole("heading", { name: "Modded" }).waitFor();
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByText(/7 mods/).waitFor();
  expect(await main.getByText(/did not finish/).count()).toBe(0);

  // A library for another version of the game gives way to the one that fits, and the row says so.
  await writeFile(path.join(mods, "old mist.jar"), MODS.find(({ name }) => name === "Mist")!.older!.jar);
  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByRole("row", { name: "Mist", exact: true }).waitFor();
  await main.getByRole("link", { name: "Add mods" }).click();
  await page.setViewportSize({ width: 1280, height: 800 });
  const place = await row("Fog").boundingBox();
  await install("Fog").click();
  await row("Fog").getByText("Installed").waitFor();
  await row("Fog").getByText("Comes with Mist · Turns off the Mist for another game version").waitFor();
  expect(await row("Fog").boundingBox()).toEqual(place);
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  expect(await files()).toEqual(expect.arrayContaining(["fog.jar", "mist.jar", "old mist.jar.disabled"]));
  expect(await readFile(path.join(mods, "mist.jar"), "utf8")).toBe(named("Mist"));
  await app.finish();
});
