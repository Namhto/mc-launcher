import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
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
  const looks = async (what: string, frame: Parameters<typeof frameProblems>[1] = { width: WIDTHS.list }) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, frame), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[0]!);
  };
  /** What the list of the presets shows. */
  const entries = () => main.getByRole("list", { name: "Your presets" }).getByRole("heading", { level: 2 }).allInnerTexts();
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

  // It opens, and the keyboard goes on from its title.
  await main.getByRole("heading", { level: 1, name: "My mods" }).waitFor();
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
  await main.getByRole("link", { name: /^Mods/, exact: true }).waitFor();
  expect(await filledActions(page)).toEqual(["Apply to an instance"]);
  await looks("mods");

  // One more comes when the names of the others are known, and each keeps its own.
  await main.getByRole("link", { name: "Add mods" }).click();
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

  // What else there is to say of it is a tab further, as in an instance.
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("slider", { name: "Memory for the game" }).waitFor();
  await main.getByRole("textbox", { name: "Name" }).fill("Building");
  await choose(main.getByRole("combobox", { name: "Builds" }), "Betas too");
  await main.getByRole("heading", { level: 1, name: "Building" }).waitFor();
  await main.getByText("More options").click();
  await looks("the settings", { width: WIDTHS.form, head: WIDTHS.list });

  await more("More", "Duplicate");
  await dialog.getByRole("button", { name: "Duplicate" }).click();
  await main.getByRole("heading", { level: 1, name: "Building copy" }).waitFor();
  expect((await readdir(folder)).sort()).toEqual(["building-copy.json", "my-mods.json"]);
  await more("More", "Delete");
  await dialog.getByRole("button", { name: "Delete" }).click();
  // The list is there again.
  await expect.poll(entries).toEqual(["Building"]);
  await main.getByText("2 mods", { exact: true }).waitFor();
  await page.goBack();
  await main.getByRole("heading", { level: 1, name: "Building", exact: true }).waitFor();
  expect(await readdir(folder)).toEqual(["my-mods.json"]);
  expect(await readdir(first.recycleBin)).toEqual(["building-copy.json"]);
  await first.finish();

  // One from before had a description. It is not shown any more, and stays in the file.
  await writeFile(path.join(folder, "my-mods.json"), JSON.stringify({ ...(await kept("my-mods")), description: "For houses" }));
  // A file that somebody has damaged stands beside it, and the list of the other is there without a network.
  await writeFile(path.join(folder, "broken.json"), "{");
  const second = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" });
  page = second.page;
  main = page.getByRole("main");
  await page.getByRole("link", { name: "Presets" }).click();
  await expect.poll(entries).toEqual(["Building", "broken"]);
  await looks("damaged");
  await main.getByRole("button", { name: "Open folder of broken" }).waitFor();
  await main.getByRole("button", { name: "Delete broken" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
  await expect.poll(entries).toEqual(["Building"]);
  expect(await readdir(folder)).toEqual(["my-mods.json"]);
  await main.getByRole("link", { name: "Building", exact: true }).click();
  expect(await main.getByText("For houses").count()).toBe(0);
  await main.getByRole("link", { name: "Settings" }).click();
  await choose(main.getByRole("combobox", { name: "Builds" }), "Releases only");
  await expect.poll(async () => await kept("my-mods")).toMatchObject({ name: "Building", description: "For houses", builds: "release", entries: [{ slug: "mod00001" }, {}] });
  await main.getByRole("link", { name: /^Mods/ }).click();
  await expect.poll(names).toEqual(["mod00001", "mod00003"]);
  await second.finish();
});

test.skipIf(!inject("testBuild"))("G2-24 Each of a dozen presets opens from the list, which has no empty strip, and Back leads to where the player was", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "presets");
  await mkdir(folder, { recursive: true });
  for (const letter of "ABCDEFGHIJKL") {
    const entries = letter === "L" ? [{ source: "modrinth", project: "mod00000", slug: "lamps" }] : [];
    await writeFile(path.join(folder, `${letter.toLowerCase()}.json`), JSON.stringify({ schema: 1, name: `Preset ${letter}`, loader: "fabric", entries }));
  }
  // Two instances have the last one, and one of them has a name as long as it can be.
  for (const [id, name] of [["one", "Survival"], ["two", "W".repeat(60)]] as const) {
    await mkdir(path.join(dataFolder, "instances", id), { recursive: true });
    const instance = { schema: 1, name, game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER }, presets: ["l"] };
    await writeFile(path.join(dataFolder, "instances", id, "instance.json"), JSON.stringify(instance));
  }
  const title = (name: string) => main.getByRole("heading", { level: 1, name, exact: true });
  const used = `Survival, ${"W".repeat(60)}`;

  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("listitem").nth(11).waitFor();
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    // Two names in a wide window, and their number in a narrow one: never both.
    const [names, count] = [main.getByText(used, { exact: true }), main.getByText("2 instances", { exact: true })].map((words) => words.filter({ visible: true }));
    await expect.poll(async () => [await names!.count(), await count!.count()]).toEqual(size.width > 1100 ? [1, 0] : [0, 1]);
    expect(await frameProblems(page, { width: WIDTHS.list }), `the list ${size.width}`).toEqual([]);
    // Every row is as wide as the card, and there is no second bar inside the page.
    const [list, row, scrolls] = await main.getByRole("list", { name: "Your presets" }).evaluate((list) => [list.clientWidth, list.lastElementChild!.clientWidth, list.scrollHeight - list.clientHeight]);
    expect(row).toBe(list);
    expect(scrolls).toBe(0);
  }

  // A press anywhere on the row opens it, from the end of a list that is longer than the window.
  await page.setViewportSize(WINDOWS[0]!);
  const last = main.getByRole("listitem").last();
  await last.scrollIntoViewIfNeeded();
  const box = (await last.boundingBox())!;
  // The instances are a part of the row, and the button at its end is not.
  const cell = (await last.getByText("Used by").boundingBox())!;
  await page.mouse.click(cell.x + 5, box.y + box.height / 2);
  await title("Preset L").waitFor();
  expect(await page.evaluate(() => document.documentElement.scrollTop)).toBe(0);
  await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe("Preset L");
  // The question before it goes names both instances.
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await page.getByRole("dialog").getByText(`Survival, ${"W".repeat(60)}`).waitFor();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await page.goBack();
  await title("Presets").waitFor();

  // A text that is too long says so, also when the player goes on at once.
  await main.getByRole("link", { name: "Preset A", exact: true }).click();
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("textbox", { name: "Name" }).fill("a".repeat(61));
  await main.getByRole("link", { name: "Presets" }).click({ delay: 200 });
  await title("Presets").waitFor();
  await main.getByText("Preset A was not changed. This name is too long. A name has 60 characters at most.", { exact: true }).waitFor();
  await app.finish();
});
