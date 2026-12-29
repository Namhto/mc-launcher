import { readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { type Mod, modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const MODS: Mod[] = [
  { name: "Lamps", category: "decoration", downloads: 900 },
  // It has only a beta, for another version, and is offered all the same.
  { name: "Early Lamps", downloads: 800, builds: [{ stage: "beta", game: "1.0" }] },
  { name: "Another Loader", downloads: 700, builds: [{ loader: "forge" }] },
  { name: "W".repeat(90), downloads: 1 },
];

test.skipIf(!inject("testBuild"))("G2-24 A preset is made, filled and changed, and is the same after a restart", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const services = { MC_LAUNCHER_TEST_SERVICES: server.address };
  const first = await startApp(inject("executable"), undefined, services);
  let { page } = first;
  const { dataFolder } = first;
  let main = page.getByRole("main");
  const folder = path.join(dataFolder, "presets");
  const kept = async (id: string) => JSON.parse(await readFile(path.join(folder, `${id}.json`), "utf8")) as { entries: unknown[] };
  /** Looks at the screen in every window. */
  const looks = async (what: string) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[0]!);
  };
  const focused = () => page.evaluate(() => document.activeElement?.textContent);
  const more = async (of: string, entry: string) => {
    await main.getByRole("button", { name: of, exact: true }).click();
    await page.getByRole("menuitem", { name: entry }).click();
  };

  // Without a preset there is one thing to do.
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByText("No presets yet.").waitFor();
  expect(await filledActions(page)).toEqual(["New preset"]);
  await looks("none");
  await main.getByRole("button", { name: "New preset" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Create" }).click();
  await dialog.getByText("Give the preset a name.").waitFor();
  await dialog.getByRole("textbox", { name: "Name" }).fill("My mods");
  await page.keyboard.press("Enter");

  // The keyboard goes on from the new one.
  await main.getByRole("heading", { name: "My mods" }).waitFor();
  await expect.poll(focused).toBe("My mods");
  expect(await filledActions(page)).toEqual(["Add mods"]);
  await looks("empty");

  // Mods for any version of the game, with nothing said about builds.
  await main.getByRole("link", { name: "Add mods" }).click();
  const found = main.locator(".rows .row-name");
  await expect.poll(() => found.allInnerTexts()).toEqual(["Lamps", "Early Lamps", "W".repeat(90)]);
  expect(await main.getByText("Betas and alphas too").count()).toBe(0);
  for (const name of ["Lamps", "Early Lamps", "W".repeat(90)]) await main.getByRole("button", { name: `Add ${name}`, exact: true }).click();
  await expect.poll(() => main.getByText("Added", { exact: true }).count()).toBe(3);
  await looks("add");
  expect((await kept("my-mods")).entries).toHaveLength(3);
  await main.getByRole("link", { name: "My mods" }).click();

  const names = () => main.getByRole("table", { name: "Mods of the preset" }).locator("tbody .row-name-short").allInnerTexts();
  await expect.poll(names).toEqual(["Lamps", "Early Lamps", "W".repeat(90)]);
  await main.getByRole("button", { name: "My mods 3 mods" }).waitFor();
  await looks("mods");

  // One goes, and the keyboard is on the one after it.
  await more("More for Lamps", "Remove");
  await main.getByText("Removed: Lamps").waitFor();
  await expect.poll(names).toEqual(["Early Lamps", "W".repeat(90)]);
  await expect.poll(focused).toBe("Early Lamps");

  // What the file does not say on its own is under More options.
  await main.getByText("More options").click();
  await main.getByRole("textbox", { name: "Name" }).fill("Building");
  await main.getByRole("textbox", { name: "Description" }).fill("For houses");
  await choose(main.getByRole("combobox", { name: "Builds" }), "Betas too");
  await main.getByRole("heading", { name: "Building" }).waitFor();
  await main.getByText("For houses").waitFor();
  await main.getByText("Changed", { exact: true }).waitFor();
  await looks("more options");

  await more("More for Building", "Duplicate");
  await dialog.getByRole("button", { name: "Duplicate" }).click();
  await main.getByRole("heading", { name: "Building copy" }).waitFor();
  expect((await readdir(folder)).sort()).toEqual(["building-copy.json", "my-mods.json"]);
  await more("More for Building copy", "Delete");
  await dialog.getByRole("button", { name: "Delete" }).click();
  await main.getByRole("heading", { name: "Building", exact: true }).waitFor();
  expect(await readdir(folder)).toEqual(["my-mods.json"]);
  expect(await readdir(first.recycleBin)).toEqual(["building-copy.json"]);
  await first.finish();

  // A file that somebody has damaged stands beside it, and the list of the other is there without a network.
  await writeFile(path.join(folder, "broken.json"), "{");
  const second = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" });
  page = second.page;
  main = page.getByRole("main");
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("heading", { name: "Building" }).waitFor();
  await main.getByText("For houses").waitFor();
  expect(await kept("my-mods")).toMatchObject({ name: "Building", description: "For houses", builds: "beta", entries: [{ slug: "mod00001" }, {}] });
  await expect.poll(names).toEqual(["mod00001", "mod00003"]);
  await main.getByRole("button", { name: "broken Cannot be read" }).click();
  await main.getByRole("button", { name: "Open folder" }).waitFor();
  await looks("damaged");
  await main.getByRole("button", { name: "Delete" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
  await main.getByRole("heading", { name: "Building" }).waitFor();
  expect(await readdir(folder)).toEqual(["my-mods.json"]);
  await second.finish();
});
