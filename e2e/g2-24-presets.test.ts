import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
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
  { name: "Late Lamps", downloads: 0 },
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
  await expect.poll(() => found.allInnerTexts()).toEqual(["Lamps", "Early Lamps", "W".repeat(90), "Late Lamps"]);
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

  // One more comes when the names of the others are known, and each keeps its own.
  await more("More for My mods", "Add mods");
  await expect.poll(() => found.allInnerTexts()).toEqual(["Late Lamps"]);
  await main.getByRole("button", { name: "Add Late Lamps" }).click();
  await expect.poll(() => main.getByText("Added", { exact: true }).count()).toBe(1);
  await main.getByRole("checkbox", { name: "Not already added" }).uncheck();
  await expect.poll(() => main.getByText("Added", { exact: true }).count()).toBe(4);
  await main.getByRole("link", { name: "My mods" }).click();
  await expect.poll(names).toEqual(["Lamps", "Early Lamps", "W".repeat(90), "Late Lamps"]);
  await more("More for Late Lamps", "Remove");
  await main.getByText("Removed: Late Lamps").waitFor();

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

test.skipIf(!inject("testBuild"))("G2-24 The chosen preset is in view, also with a dozen of them in the smallest window", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "presets");
  await mkdir(folder, { recursive: true });
  const letters = [..."ABCDEFGHIJKL"];
  // The last one is longer than any window.
  const entries = Array.from({ length: 40 }, (_, at) => ({ source: "modrinth", project: `other${String(at).padStart(3, "0")}`, slug: `other-${at}` }));
  for (const letter of letters) {
    const preset = { schema: 1, name: `Preset ${letter}`, loader: "fabric", entries: letter === "L" ? entries : [] };
    await writeFile(path.join(folder, `${letter.toLowerCase()}.json`), JSON.stringify(preset));
  }
  const title = (name: string) => main.getByRole("heading", { level: 2, name, exact: true });
  /** Whether all of it stands in the window, above the notice. */
  const isInView = async (part: ReturnType<typeof title>) => {
    const [box, notice] = await Promise.all([part, page.getByText("Not an official Minecraft product")].map((one) => one.boundingBox()));
    return box!.y >= 0 && box!.y + box!.height <= notice!.y;
  };
  const choose = (name: string) => main.getByRole("button", { name: new RegExp(`^${name}`) });

  await page.getByRole("link", { name: "Presets" }).click();
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    for (const letter of ["L", "F", "A"]) {
      const name = `Preset ${letter}`;
      await choose(name).focus();
      await page.keyboard.press("Enter");
      await title(name).waitFor();
      // The keyboard stays in the list, for the next one.
      await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-pressed"))).toBe("true");
      expect(await isInView(title(name)), `${name} ${size.width}`).toBe(true);
      expect(await isInView(choose(name)), `${name} in the list ${size.width}`).toBe(true);
      expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
      if (letter === "A") expect(await isInView(main.getByRole("link", { name: "Add mods" })), `Add mods ${size.width}`).toBe(true);
    }
  }

  // From the end of a long one to the beginning of the next.
  await page.setViewportSize(WINDOWS[1]!);
  await choose("Preset L").click();
  await title("Preset L").waitFor();
  await page.evaluate(() => (document.documentElement.scrollTop = 1000));
  await choose("Preset K").click();
  await title("Preset K").waitFor();
  expect(await isInView(title("Preset K"))).toBe(true);

  // A new one, and what there is to do with it.
  await page.setViewportSize(WINDOWS[0]!);
  await main.getByRole("button", { name: "New preset" }).click();
  await page.getByRole("dialog").getByRole("textbox").fill("Preset M");
  await page.keyboard.press("Enter");
  await title("Preset M").waitFor();
  await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe("Preset M");
  for (const part of [title("Preset M"), choose("Preset M"), main.getByRole("link", { name: "Add mods" })]) expect(await isInView(part)).toBe(true);
  await main.getByRole("link", { name: "Add mods" }).click();
  await main.getByRole("button", { name: "Add Lamps" }).click();
  await main.getByRole("link", { name: "Preset M" }).click();
  await title("Preset M").waitFor();
  expect(await isInView(title("Preset M"))).toBe(true);
  expect(await isInView(choose("Preset M"))).toBe(true);

  // A new name moves it in the list, where it is still in view.
  await page.setViewportSize(WINDOWS[1]!);
  await choose("Preset A").click();
  await main.getByText("More options").click();
  await main.getByRole("textbox", { name: "Name" }).fill("Zzz");
  await page.keyboard.press("Enter");
  await expect.poll(() => main.locator(".presets-choice").last().innerText()).toMatch(/^Zzz/);
  expect(await isInView(choose("Zzz"))).toBe(true);
  expect(await main.locator(".presets-list").evaluate((list) => list.scrollTop)).toBeGreaterThan(0);

  // In a small window the list is above a long preset, and a new name does not take the player back to it.
  await page.setViewportSize(WINDOWS[0]!);
  await choose("Preset L").click();
  await title("Preset L").waitFor();
  await expect.poll(() => main.getByRole("table", { name: "Mods of the preset" }).locator("tbody tr").count()).toBe(40);
  const field = main.getByRole("textbox", { name: "Name" });
  if (!(await field.isVisible())) await main.getByText("More options").click();
  await field.fill("Zzz long");
  const scrolled = () => page.evaluate(() => document.documentElement.scrollTop);
  const before = await scrolled();
  expect(before).toBeGreaterThan(500);
  await page.keyboard.press("Enter");
  await expect.poll(() => main.locator(".presets-choice").last().innerText()).toMatch(/^Zzz long/);
  expect(Math.abs((await scrolled()) - before)).toBeLessThan(100);
  await page.setViewportSize(WINDOWS[1]!);
  await main.getByRole("button", { name: "Zzz Nothing in it yet", exact: true }).click();
  await title("Zzz").waitFor();
  await main.getByText("More options").click();

  // A text that is too long says so, also when the player goes on to another one at once.
  await main.getByRole("textbox", { name: "Description" }).fill("a".repeat(301));
  // Nothing moves away under the pointer when that comes between the press and its end.
  await choose("Preset J").click({ delay: 200 });
  await title("Preset J").waitFor();
  await main.getByText("Zzz was not changed. This description is too long. It has 300 characters at most.", { exact: true }).waitFor();
  await app.finish();
});
