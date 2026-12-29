import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { aMod } from "./mods";
import { LOADER, mojang } from "./mojang";
import { behindTheNotice, filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", downloads: 900, needs: ["Glass"], builds: [{ stage: "beta" }] },
  { name: "Glass", downloads: 800 },
  { name: "Candles", downloads: 500 },
  { name: "Torches", downloads: 400 },
];

test.skipIf(!inject("testBuild"))("G2-19 The Mods tab says what each mod is, and shows more when the player wants it", async () => {
  const source = modrinth(MODS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder, browserFile } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(folder, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const names = () => main.getByRole("rowheader").evaluateAll((all) => all.map((one) => one.closest("tr")!.getAttribute("aria-label")));
  const choose = async (of: string, entry: string) => {
    await main.getByRole("button", { name: `More for ${of}`, exact: true }).click();
    await page.getByRole("menu").getByText(entry, { exact: true }).click();
  };
  const opened = async () => (await readFile(browserFile, "utf8").catch(() => "")).split("\n").filter(Boolean);

  // A link to the instance opens its mods. Without any, the folder is there for the player all the same.
  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByText("No mods yet.").waitFor();
  await choose("Mods", "Open the mods folder");
  await expect.poll(opened).toEqual([mods]);

  await main.getByRole("link", { name: "Add mods" }).click();
  await main.getByRole("checkbox", { name: "Betas and alphas too" }).check();
  for (const name of ["Lamps", "Candles", "Torches"]) {
    await main.getByRole("button", { name: `Install ${name}`, exact: true }).click();
    const question = page.getByRole("dialog").getByRole("button", { name: "Install" });
    const installed = main.locator(".rows .row").filter({ hasText: name }).first().getByText("Installed");
    await question.or(installed).first().waitFor();
    if (await question.isVisible()) await question.click();
    await installed.waitFor();
  }
  await writeFile(path.join(mods, "own.jar"), aMod("Own lights", ">=0.1.0", { description: "Lights that only I have." }));
  await main.getByRole("link", { name: "Modded" }).click();

  // What each is and why it is there, without a technical word.
  await row("Lamps").getByText("Beta", { exact: true }).waitFor();
  await row("Lamps").getByText("Up to date").waitFor();
  await row("Glass").getByText("Added because Lamps needs it").waitFor();
  await row("Own lights").getByText("Lights that only I have.").waitFor();
  expect(await names()).toEqual(["Candles", "Glass", "Lamps", "Own lights", "Torches"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);
  expect(await main.getByText("glass.jar").count()).toBe(0);
  expect(await main.getByText(/of \d+ mods|Showing/).count()).toBe(0);
  expect((await filledActions(page)).length).toBeLessThanOrEqual(1);

  // The filter, and the way back from it.
  const field = main.getByRole("searchbox", { name: "Filter installed mods" });
  await field.fill("lig");
  await expect.poll(names).toEqual(["Own lights"]);
  await field.fill("nothing like it");
  await main.getByText("No mod here has that in its name.").waitFor();
  await main.getByRole("button", { name: "Show all mods" }).click();
  await expect.poll(async () => (await names()).length).toBe(5);

  // The versions and sources, beside the name or below it.
  await choose("Mods", "Show versions and sources");
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    await row("Glass").getByText("glass.jar").filter({ visible: true }).waitFor();
    await row("Glass").getByText("Modrinth", { exact: true }).filter({ visible: true }).waitFor();
    expect(await main.getByRole("columnheader", { name: "Source" }).isVisible()).toBe(size.width > 1100);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }
  await choose("Mods", "Show versions and sources");
  expect(await main.getByText("glass.jar").count()).toBe(0);
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  expect((await behindTheNotice(page)).hidden).toEqual([]);

  // The details of one mod, and then the keyboard is where it was.
  await choose("Glass", "Details");
  const details = page.getByRole("dialog", { name: "Glass" });
  for (const said of ["glass.jar", "Modrinth", "Lamps needs it"]) await details.getByText(said, { exact: true }).waitFor();
  await page.keyboard.press("Escape");
  await details.waitFor({ state: "detached" });
  expect(await main.getByRole("button", { name: "More for Glass" }).evaluate((one) => one === document.activeElement)).toBe(true);
  await choose("Glass", "Open its page on Modrinth");
  await expect.poll(opened).toEqual([mods, "https://modrinth.com/mod/mod00001"]);

  // Modrinth is asked anew although it has just answered.
  MODS.find((mod) => mod.name === "Candles")!.hasNewer = true;
  await choose("Mods", "Check for updates now");
  await main.getByText("1 update available.").waitFor();
  MODS.find((mod) => mod.name === "Candles")!.hasNewer = false;
  await choose("Mods", "Check for updates now");
  await main.getByText("No newer versions found.").waitFor();

  // A newer version that does not fit the others is refused, and is not denied either.
  Object.assign(MODS.find((mod) => mod.name === "Candles")!, { hasNewer: true, newerAgainst: ["Torches"] });
  await choose("Mods", "Check for updates now");
  await main.getByText("1 update available.").waitFor();
  await choose("Candles", "Update this mod");
  await main.getByText("The newer version does not fit the other mods of this instance: Candles.").waitFor();
  await row("Candles").getByText("Its newer version does not fit the other mods here").waitFor();
  await choose("Mods", "Check for updates now");
  await main.getByText("No newer versions found that fit the other mods here.").waitFor();
  expect(await main.getByText("The newer version does not fit the other mods of this instance: Candles.").count()).toBe(0);
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);

  // Of a library that nothing here needs any more, nobody says that.
  await rm(path.join(mods, "lamps.jar"));
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect.poll(names).toEqual(["Candles", "Glass", "Own lights", "Torches"]);
  expect(await main.getByText("Added because Lamps needs it").count()).toBe(0);

  // Nobody can tell what a later launcher has written, but the mods are there.
  await writeFile(path.join(mods, "..", "..", "content.lock.json"), JSON.stringify({ schema: 2 }));
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("navigation").getByRole("link", { name: /^Mods/ }).click();
  await main.getByRole("button", { name: "Try again" }).waitFor();
  expect(await main.getByText(/No mods yet/).count()).toBe(0);
  await app.finish();
});
