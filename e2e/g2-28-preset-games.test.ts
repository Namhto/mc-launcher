import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

const both = [{ game: "1.1" }, { game: "1.0" }];
const MODS: Mod[] = [
  { name: "Lamps", builds: both },
  { name: "Early Lamps", builds: [{ game: "1.1", stage: "beta" }, { game: "1.0" }] },
  { name: "Late Lamps", builds: [{ game: "1.0" }] },
  { name: "W".repeat(60), builds: both },
  { name: "Another Loader", builds: [{ game: "1.1", loader: "neoforge" }] },
];
const FABRIC = { kind: "fabric", version: LOADER };
const FILE = "cache/preset-builds.json";

test.skipIf(!inject("testBuild"))("G2-28 A preset says for which game versions of the instances it is ready", async () => {
  const lamps = modrinth(MODS);
  const server = await mojang(lamps.answers);
  const first = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { dataFolder } = first;
  let { page } = first;
  let main = page.getByRole("main");
  const instance = async (id: string, version: string, loader?: object) => {
    await mkdir(path.join(dataFolder, "instances", id), { recursive: true });
    await writeFile(path.join(dataFolder, "instances", id, "instance.json"), JSON.stringify({ schema: 1, name: id, game: { version, type: "release" }, loader }));
  };
  const openPresets = async () => {
    // The way back of the preset is there for a moment longer, and is called the same.
    const sidebar = page.getByRole("navigation", { name: "Main" });
    await sidebar.getByRole("link", { name: "Instances" }).click();
    await sidebar.getByRole("link", { name: "Presets" }).click();
    await main.getByRole("link", { name: "Mine", exact: true }).click();
    await main.getByRole("heading", { level: 1, name: "Mine" }).waitFor();
  };
  /** What is in the cells: the words, and what a sign stands for. */
  const table = () =>
    main.getByRole("table").evaluate((table) =>
      [...table.querySelectorAll("tr")].map((row) =>
        [...row.children].slice(0, -1).map((cell) => (cell as HTMLElement).innerText.trim() || cell.querySelector("[role=img]")?.getAttribute("aria-label") || ""),
      ),
    );
  const looks = async (what: string) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[1]!);
  };
  /** How often Modrinth was asked for the builds of a mod. */
  const questions = () => lamps.asked.filter(({ pathname }) => pathname.endsWith("/version")).length;

  await instance("new", "1.1");
  // The stand-in for Fabric supports 1.1 alone, so the instance shows that there is a loader.
  await instance("old", "1.0", FABRIC);
  await instance("old too", "1.0");
  await mkdir(path.join(dataFolder, "presets"), { recursive: true });
  const entries = MODS.map((_, at) => ({ source: "modrinth", project: `mod${String(at).padStart(5, "0")}` }));
  await writeFile(path.join(dataFolder, "presets", "mine.json"), JSON.stringify({ schema: 1, name: "Mine", loader: "fabric", entries }));

  await openPresets();
  const full = [
    ["Mod", "1.1", "1.0"],
    ["Lamps", "Ready", "Ready"],
    ["Early Lamps", "Beta", "Ready"],
    ["Late Lamps", "No build yet", "Ready"],
    ["W".repeat(60), "Ready", "Ready"],
    ["Another Loader", "No build yet", "No build yet"],
    ["Ready to install", "2 of 5", "4 of 5"],
  ];
  await expect.poll(table).toEqual(full);
  await looks("the table");
  // What can be done with the preset stands in one line beside its name, in the smallest window too.
  await page.setViewportSize({ width: 960, height: 600 });
  const tops = await main.locator(".screen-head > :is(.button, .more-menu)").evaluateAll((all) => all.map((one) => one.getBoundingClientRect().top));
  expect(tops).toHaveLength(3);
  expect(new Set(tops).size).toBe(1);
  await main.getByRole("button", { name: "More for Mods" }).click();
  await page.getByRole("menuitemcheckbox", { name: "Show version numbers" }).click();
  await expect.poll(async () => (await table())[1]).toEqual(["Lamps", "1.0", "1.1"]);
  await looks("with numbers");

  // One question for each mod, and none more when the player comes back.
  expect(questions()).toBe(5);
  await openPresets();
  await expect.poll(table).toEqual(full);

  // Betas are as good when the preset takes them.
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("combobox", { name: "Builds" }).click();
  await page.getByRole("option", { name: "Betas too" }).click();
  await main.getByRole("link", { name: "Mods 5" }).click();
  await expect.poll(async () => (await table()).at(-1)).toEqual(["Ready to install", "3 of 5", "4 of 5"]);
  expect(questions()).toBe(5);
  await first.finish();

  // Without a network an old answer is there, and says that it is old. Versions that do not fit come in pages.
  const file = path.join(dataFolder, FILE);
  await writeFile(file, (await readFile(file, "utf8")).replace(/"updated":\s*\d+/g, '"updated": 1'));
  const second = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" });
  page = second.page;
  main = page.getByRole("main");
  await openPresets();
  await main.getByText("Modrinth did not answer, so there can be newer builds than these.").waitFor();
  expect((await table()).at(-1)).toEqual(["Ready to install", "3 of 5", "4 of 5"]);
  for (const version of ["0.5", "0.3", "0.2-with-a-long-name"]) await instance(version, version);
  await instance("0.4", "0.4", FABRIC);
  await openPresets();
  await main.getByRole("button", { name: "Try again" }).waitFor();
  await expect.poll(async () => (await table())[0]).toEqual(["Mod", "1.1", "1.0", "0.5", "0.4"]);
  await expect.poll(async () => (await table())[1]).toEqual(["Unknown mod", "Ready", "Ready", "No Fabric", "Not checked yet"]);
  await looks("pages");
  await main.getByRole("button", { name: "Next", exact: true }).click();
  await expect.poll(async () => (await table())[0]).toEqual(["Mod", "0.3", "0.2-with-a-long-name"]);
  await second.finish();
});
