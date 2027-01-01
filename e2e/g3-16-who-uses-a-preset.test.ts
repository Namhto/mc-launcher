import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { aPng } from "./mods";
import { LOADER, mojang } from "./mojang";
import { behindTheNotice, filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const COLOURS = ["violet", "green", "blue", "yellow", "copper", "red", "grey"];
/** The last one has no icon. */
const MODS: Mod[] = ["Lamps", "Candles", "Torches", "Lanterns", "Beacons"].map((name, at) => (at === 4 ? { name } : { name, icon: aPng(64, [60 * at, 120, 200 - 40 * at]) }));

test.skipIf(!inject("testBuild"))("G3-16 A preset shows what is in it and which instances use it, and leads to them", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instance = async (id: string, name: string, colour: string, presets: string[]) => {
    await mkdir(path.join(dataFolder, "instances", id, ".minecraft"), { recursive: true });
    const kept = { schema: 1, name, colour, game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER }, presets };
    await writeFile(path.join(dataFolder, "instances", id, "instance.json"), JSON.stringify(kept));
  };
  const preset = async (id: string, name: string, mods: number[], more: object = {}, packs: string[] = []) => {
    const entries = [...mods.map((at) => ({ source: "modrinth", project: `mod0000${at}` })), ...packs.map((kind, at) => ({ source: "modrinth", project: `pack000${at}`, kind }))];
    await mkdir(path.join(dataFolder, "presets"), { recursive: true });
    await writeFile(path.join(dataFolder, "presets", `${id}.json`), JSON.stringify({ schema: 1, name, loader: "fabric", entries, ...more }));
  };
  await preset("a", "All of them", [0, 1, 2, 3, 4], { java: { memoryMb: 4096 } }, ["resourcepack", "resourcepack", "shaderpack", "datapack"]);
  await preset("b", "Everything for the long winter on our server with my friends", [4, 1], { java: { memoryMb: 4096 }, description: "For the winter" });
  await preset("c", "Just lamps", [0]);
  await preset("d", "More memory", [], { java: { memoryMb: 8192 } });
  await preset("e", "New one", []);
  await preset("f", "Zoo", [0]);
  // Seven have the first one, two of those the second one, and one the settings.
  for (const [at, colour] of COLOURS.entries()) await instance(`one-${at}`, at === 1 ? "W".repeat(60) : `Survival ${at}`, colour, ["a", ...(at < 2 ? ["b"] : []), ...(at === 2 ? ["d"] : [])]);

  for (let at = 0; at < 20; at++) await instance(`zoo-${at}`, `Zoo ${at}`, COLOURS[at % 7]!, ["f"]);

  const looks = async (what: string, frame: Parameters<typeof frameProblems>[1] = { width: WIDTHS.list }) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, frame), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[0]!);
    expect((await behindTheNotice(page)).hidden, what).toEqual([]);
  };

  await page.getByRole("link", { name: "Presets" }).click();
  const row = (name: string) => main.getByRole("listitem").filter({ hasText: name });
  await row("All of them").getByText("7 instances").filter({ visible: true }).waitFor();
  /** How many icons each picture has that the window has drawn, and how many plain cubes. */
  const pictures = () =>
    main.locator(".preset-picture").evaluateAll((all) =>
      all.map((picture) => [[...picture.querySelectorAll("img")].filter(({ naturalWidth }) => naturalWidth > 0).length, picture.querySelectorAll(".mod-picture > svg").length]),
    );
  await expect.poll(pictures).toEqual([[4, 0], [1, 1], [1, 0], [0, 0], [0, 0], [1, 0]]);
  expect(await main.locator(".entry-row-words p").allInnerTexts()).toEqual(["5 mods · 2 resource packs · 1 shader pack · 1 data pack · 4 GB for the game", "2 mods · 4 GB for the game", "1 mod", "Java settings only · 8 GB for the game", "Nothing in it yet", "1 mod"]);
  await row("Just lamps").getByText("No instance uses it").waitFor();
  expect(await filledActions(page)).toEqual([]);
  await looks("the list");
  // What belongs together stands at one edge from row to row, and the pictures are as large as those of the instances.
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    const edges = await main.getByRole("listitem").evaluateAll((rows) =>
      rows.map((row) => [".preset-picture", "h2", ".used-by-cell", ".button"].map((part) => Math.round(row.querySelector(part)!.getBoundingClientRect().left))),
    );
    expect(new Set(edges.map((each) => each.join())).size, `${size.width}`).toBe(1);
  }
  await page.setViewportSize(WINDOWS[0]!);
  // Five pictures leave their number its room.
  const many = row("Zoo").getByText("20 instances").filter({ visible: true });
  expect(await many.evaluate((count) => count.scrollWidth <= count.clientWidth)).toBe(true);

  // The button of a row leads on at once.
  await main.getByRole("link", { name: "Add mods to New one" }).click();
  await main.getByRole("heading", { level: 1, name: "Add mods" }).waitFor();
  await page.goBack();
  await main.getByRole("link", { name: "Apply Just lamps to an instance" }).click();
  await main.getByRole("heading", { level: 1, name: "Apply Just lamps" }).waitFor();
  // The way back leads to where the player was.
  await main.getByRole("link", { name: "Presets", exact: true }).click();
  await main.getByRole("heading", { level: 1, name: "Presets" }).waitFor();

  // Seven instances are a line of the same height as none, and the tabs stay where they are.
  const tabs = () => main.locator(".tabs").evaluate((tabs) => tabs.getBoundingClientRect().top);
  const end = () => main.locator(".screen-head").evaluate((head) => head.getBoundingClientRect().bottom);
  await main.getByRole("link", { name: "Just lamps", exact: true }).click();
  // The list says the same in several rows.
  await main.getByRole("heading", { level: 1, name: "Just lamps" }).waitFor();
  await main.getByText("No instance uses it").waitFor();
  const places: number[] = [];
  const ends: number[] = [];
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    places.push(await tabs());
    ends.push(await end());
  }
  await page.goBack();
  await main.getByRole("link", { name: "All of them", exact: true }).click();
  const users = main.locator(".used-by");
  await users.getByRole("link").first().waitFor();
  expect(await users.getByRole("link").count()).toBe(3);
  for (const [at, size] of WINDOWS.entries()) {
    await page.setViewportSize(size);
    expect(await tabs(), `${size.width}`).toBe(places[at]);
  }
  await looks("a preset with many");

  // The others are in a menu, and the keyboard opens one of them.
  await page.setViewportSize(WINDOWS[1]!);
  await users.getByRole("button", { name: "4 more instances that use this preset" }).focus();
  await page.keyboard.press("Enter");
  expect(await page.getByRole("menuitem").count()).toBe(4);
  await page.keyboard.press("End");
  const last = await page.evaluate(() => document.activeElement!.textContent);
  await page.keyboard.press("Enter");
  await expect.poll(() => main.getByRole("heading", { level: 1 }).innerText()).toBe(last);
  await page.goBack();

  // So does a press on one in the line, and the keyboard on it.
  const first = users.getByRole("link").first();
  const name = await first.innerText();
  await first.click();
  await expect.poll(() => main.getByRole("heading", { level: 1 }).innerText()).toBe(name);
  // The head of an instance ends at the same height.
  for (const [at, size] of WINDOWS.entries()) {
    await page.setViewportSize(size);
    expect(Math.abs((await end()) - ends[at]!), `an instance ${size.width}`).toBeLessThan(1);
  }
  await page.goBack();
  await first.focus();
  await page.keyboard.press("Enter");
  await expect.poll(() => main.getByRole("heading", { level: 1 }).innerText()).toBe(name);
  await page.goBack();

  // A long name of the preset, and one of an instance. The description from before is nowhere.
  await main.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: /^Everything for/ }).click();
  await users.getByRole("link").nth(1).waitFor();
  await looks("a preset with a long name");
  // The name takes two lines before a button leaves its place beside it.
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    const tops = await main.locator(".screen-head > :is(.button, .more-menu)").evaluateAll((all) => all.map((one) => one.getBoundingClientRect().top));
    expect(tops, `${size.width}`).toEqual([50, 50, 50]);
  }
  // The words of the links are in line with those before them.
  const middles = await users.locator("span:not(:has(*))").evaluateAll((words) => words.map((word) => word.getBoundingClientRect()).map(({ top, bottom }) => Math.round((top + bottom) / 2)));
  const middle = await users.evaluate((line) => line.getBoundingClientRect()).then(({ top, bottom }) => Math.round((top + bottom) / 2));
  expect(new Set(middles)).toEqual(new Set([middle]));
  // The long one leaves the short one its room.
  await page.setViewportSize(WINDOWS[0]!);
  expect(await users.getByRole("link").evaluateAll((all) => all.map((link) => link.lastElementChild!).map((name) => name.scrollWidth > name.clientWidth))).toEqual([false, true]);
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("slider").waitFor();
  expect(await main.getByText("For the winter").count()).toBe(0);
  expect(await main.getByRole("textbox", { name: "Description" }).count()).toBe(0);
  await looks("the settings of a preset", { width: WIDTHS.form, head: WIDTHS.list });
  await app.finish();
});
