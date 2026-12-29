import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { signInWithCode, standIn } from "./microsoft";
import { type Mod, modrinth } from "./modrinth";
import { aMod } from "./mods";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

const ANY = ">=0.1.0";
const [oldLamps, newLamps] = ["1.0.0", "2.0.0"].map((version) => aMod("Lamps", ANY, { id: "lamps", version })) as [Buffer, Buffer];
const [moss, shades] = ["Moss", "Shades"].map((name) => aMod(name, ANY, { id: name.toLowerCase(), depends: { lamps: ">=2" } })) as [Buffer, Buffer];
const MODS: Mod[] = [
  { name: "Lamps", needs: ["Glass"], jar: oldLamps, newerJar: newLamps, hasNewer: true },
  { name: "Glass", jar: aMod("Glass", ANY, { id: "glass" }) },
  // Only their files say which version of Lamps they need.
  { name: "Moss", jar: moss },
  { name: "Shades", jar: shades },
];

test.skipIf(!inject("testBuild"))("G2-23 Another version of a mod takes its place, and stays", async () => {
  const microsoft = await standIn();
  const source = modrinth(MODS);
  /** Holds up the file of the newer Lamps when it is asked for the second time: the first is for the question, the second for the task. */
  const slow = { asked: Number.NEGATIVE_INFINITY, goOn: () => {} };
  const server = await mojang((request, response) => {
    if (!request.url!.startsWith("/modrinth")) return microsoft.listener(request, response);
    const answer = () => source.answers(request, response);
    if (!request.url!.endsWith("-2.jar") || ++slow.asked !== 2) return answer();
    slow.goOn = answer;
  });
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await writeFile(path.join(mods, "lamps-2.jar"), newLamps);
  await writeFile(path.join(mods, "moss.jar"), moss);
  await writeFile(path.join(mods, "shades.jar"), shades);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();
  const files = async () => (await readdir(mods)).sort();
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const dialog = page.getByRole("dialog");
  const versions = async () => (await dialog.locator("label").allInnerTexts()).map((line) => line.replace(/\s+/g, " ").trim());
  const from = async (mod: string, entry: string) => {
    await main.getByRole("button", { name: `More for ${mod}`, exact: true }).click();
    await page.getByRole("menuitem", { name: entry }).click();
  };

  await main.getByRole("link", { name: "Manage Modded" }).click();
  await row("Lamps").getByText("Up to date").waitFor();
  await from("Lamps", "Choose another version");
  await dialog.getByRole("radio").first().waitFor();
  expect(await versions()).toEqual(["2.0 Installed 20 Dec 2026", "1.0 1 Dec 2026"]);
  expect(await dialog.innerText()).not.toMatch(TECHNICAL);
  for (const window of WINDOWS) {
    await page.setViewportSize(window);
    expect(await frameProblems(page, { width: WIDTHS.list }), `at ${window.width}`).toEqual([]);
  }

  // With the keyboard alone. What does not fit is said first, and Cancel leaves all as it is.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await dialog.getByText("Shades needs another version of Lamps.").waitFor({ timeout: 20_000 });
  await dialog.getByText("Moss needs another version of Lamps.").waitFor();
  expect(await files()).toEqual(["lamps-2.jar", "moss.jar", "shades.jar"]);
  expect(await readdir(path.join(dataFolder, "cache", "mods"))).toEqual([]);
  await dialog.getByRole("button", { name: "Choose another version" }).click();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(await dialog.count()).toBe(0);

  const older = async () => {
    await from("Lamps", "Choose another version");
    await dialog.getByRole("radio", { name: /^1\.0/ }).click();
    await dialog.getByRole("button", { name: "Use this version" }).click();
    await dialog.getByRole("button", { name: "Use it anyway" }).click({ timeout: 20_000 });
  };

  // A file that is not the right one changes nothing. The question has looked at the files, and the task gets them anew.
  const glass = MODS.find((mod) => mod.name === "Glass")!;
  const lock = await readFile(path.join(folder, "content.lock.json"), "utf8");
  await from("Lamps", "Choose another version");
  await dialog.getByRole("radio", { name: /^1\.0/ }).click();
  await dialog.getByRole("button", { name: "Use this version" }).click();
  await dialog.getByRole("button", { name: "Use it anyway" }).waitFor({ timeout: 20_000 });
  glass.isDamaged = true;
  await dialog.getByRole("button", { name: "Use it anyway" }).click();
  await main.getByText(/Nothing was changed\.$/).waitFor({ timeout: 30_000 });
  expect(await files()).toEqual(["lamps-2.jar", "moss.jar", "shades.jar"]);
  expect(await readFile(path.join(folder, "content.lock.json"), "utf8")).toBe(lock);
  glass.isDamaged = false;

  // It brings what it needs, stays, and is in no update.
  await older();
  await row("Lamps").getByText("Stays on the version that you chose").waitFor({ timeout: 30_000 });
  expect(await files()).toEqual(["glass.jar", "lamps.jar", "moss.jar", "shades.jar"]);
  await main.getByText("Lamps 1.0 is there, and stays until you let it be updated again. With it came: Glass").waitFor();
  await main.getByRole("button", { name: "More for Mods", exact: true }).click();
  await page.getByRole("menuitem", { name: "Check for updates now" }).click();
  await main.getByText("No newer versions found. A mod that stays on a chosen version is not looked at.").waitFor();
  await row("Lamps").getByText("Not updated").waitFor();
  expect(await main.getByText(/available\.?$/).count()).toBe(0);
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);

  // Go back brings the one from before, and no library.
  await main.getByRole("button", { name: "Go back to the mods from before the update" }).click();
  await main.getByText("The mods are as before the update").waitFor();
  expect(await files()).toEqual(["lamps-2.jar", "moss.jar", "shades.jar"]);
  await row("Lamps").getByText("Up to date").waitFor();

  // One entry lets it be updated again.
  await older();
  await row("Lamps").getByText("Not updated").waitFor({ timeout: 30_000 });
  const stays = main.getByText(/stays until you let it be updated again/);
  await stays.waitFor();
  await from("Lamps", "Let it be updated again");
  await main.getByText("1 update available.").waitFor();
  expect(await stays.count()).toBe(0);

  // Where the mods stop the game, the version that fits is one choice away.
  await main.getByRole("button", { name: "Play Modded" }).click();
  const found = main.getByRole("group", { name: "Mods that do not fit" });
  await found.getByText("Shades needs another version of Lamps.").waitFor({ timeout: 20_000 });
  // Each in an entry of its own, with its own way to help.
  expect(await found.getByRole("listitem").count()).toBe(2);
  for (const name of ["Moss", "Shades"]) await found.getByRole("button", { name: `Remove ${name}` }).waitFor();
  expect((await filledActions(page)).length).toBeLessThanOrEqual(1);
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  slow.asked = 0;
  const remove = found.getByRole("button", { name: "Remove Moss" });
  const before = await remove.boundingBox();
  await found.getByRole("button", { name: "Choose another version of Lamps" }).first().click();
  await dialog.getByRole("radio", { name: /^2\.0/ }).click();
  await dialog.getByRole("button", { name: "Use this version" }).click();
  // What stands beside the button stays where it is while it says how far the work is.
  await found.getByRole("button", { name: /^Updating/ }).first().waitFor();
  await expect.poll(() => slow.asked, { timeout: 20_000 }).toBe(2);
  expect(await remove.boundingBox()).toEqual(before);
  slow.goOn();
  await found.getByText("The game can start with your mods now.").waitFor({ timeout: 30_000 });
  expect(await files()).toEqual(["glass.jar", "lamps-2.jar", "moss.jar", "shades.jar"]);
  await app.finish();
});
