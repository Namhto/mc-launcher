import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { Cell, CoreError, EntrySeen, PresetChange, PresetGames, PresetSeen } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import type { PresetPart } from "../shell/route";
import { NO_JAVA } from "./java-in-tests";
import { PresetParts } from "./PresetScreen";
import { forgetModNames } from "./useModNames";

const ready = (version: string, stage: "release" | "beta" = "release"): Cell => ({ type: "ready", data: { version, stage } });
const beta: Cell = { type: "unfinished", data: { version: "0.9", stage: "beta" } };
const missing: Cell = { type: "missing" };
const notKnown: Cell = { type: "notKnown" };

const entry = (project: string, kind: EntrySeen["kind"] = "mod") => ({ project, kind, short: null });
const mine = (more: Partial<PresetSeen> = {}): PresetSeen => ({
  id: "mine",
  name: "Mine",
  builds: "release",
  java: NO_JAVA,
  entries: [entry("sodium"), entry("zoomify")],
  fabric: "needed",
  brings: true,
  ...more,
});
/** The answer about these versions: how many mods are ready, and what each entry has. */
const about = (versions: Record<string, number | null>, cells: Record<string, Cell[]>, more: Partial<PresetGames> = {}): PresetGames => ({
  games: Object.entries(versions).map(([id, ready]) => ({ id, ready, hasLoader: true })),
  mods: Object.keys(cells).length,
  entries: Object.entries(cells).map(([project, cells]) => ({ project, kind: "mod", cells })),
  problem: null,
  ...more,
});

/** What was known before, and what Modrinth says. */
let before: PresetGames | CoreError;
let answers: ((answer: PresetGames | CoreError) => void)[];
/** What a mod is called, unless there is no network. */
let names: ((project: string) => string) | undefined;
let asked: { preset: string; asks: boolean }[];

const nothing = about({ "26.4.1": null, "1.20.1": null }, { sodium: [notKnown, notKnown], zoomify: [notKnown, notKnown] });
const all = about({ "26.4.1": 1, "1.20.1": 2 }, { sodium: [ready("0.9.1"), ready("0.5.13")], zoomify: [missing, ready("2.14")] });

beforeEach(() => {
  forgetModNames();
  before = nothing;
  answers = [];
  asked = [];
  names = (project) => project.toUpperCase();
  const icons = iconsInTests();
  mockIPC((command, args) => {
    if (command === "icons") return icons.answer(args);
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
    if (command === "mod_names" && !names) throw { code: "network", message: "There is no network." } satisfies CoreError;
    if (command === "mod_names") return (args as { projects: string[] }).projects.map(names!);
    if (command !== "preset_games") return null;
    const question = args as (typeof asked)[number];
    asked.push(question);
    if (!question.asks) {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
      if ("code" in before) throw before;
      return before;
    }
    return new Promise((resolve, reject) => {
      // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- as the bridge does
      answers.push((answer) => ("code" in answer ? reject(answer) : resolve(answer)));
    });
  }, { shouldMockEvents: true });
});

const settled = (action: () => unknown = () => undefined) =>
  act(async () => {
    action();
    for (let step = 0; step < 5; step += 1) await Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve));
  });
const nobody = () => undefined;
const part = (preset: PresetSeen, shelf: PresetPart = "mods", onChange: (change: PresetChange) => void = nobody) => (
  <PresetParts preset={preset} users={[]} part={shelf} asked={undefined} onClose={nobody} problem="" noInstances="" hasTable onAgain={nobody} onChange={onChange} onAsk={() => Promise.resolve("")} />
);
const open = async (preset = mine()) => {
  const { rerender } = render(part(preset));
  await settled();
  return (next: PresetSeen) => settled(() => rerender(part(next)));
};
const says = (answer: PresetGames | CoreError) => settled(() => answers.at(-1)!(answer));
const press = (name: string) => settled(() => fireEvent.click(screen.getByRole("button", { name })));

/** What is in the cells: the words, and what a sign stands for. */
const table = () =>
  screen.getAllByRole("row").map((row) =>
    [...row.children].slice(0, -1).map((cell) => {
      const signs = within(cell as HTMLElement).queryAllByRole("img");
      return [...signs.map((sign) => sign.getAttribute("aria-label")), cell.textContent].filter(Boolean).join(" ");
    }),
  );

test("each mod has a sign for each version, and the last row counts", async () => {
  await open();
  await says(all);
  expect(table()).toEqual([
    ["Mod", "26.4.1", "1.20.1"],
    ["SODIUM", "Ready", "Ready"],
    ["ZOOMIFY", "No build yet", "Ready"],
    ["Ready to install", "1 of 2", "2 of 2"],
  ]);
  // Only what is not complete is to be read.
  expect([...document.querySelectorAll("tr:last-child .preset-to-read")].map((cell) => cell.textContent)).toEqual(["1 of 2"]);
  screen.getByText("The columns are the game versions of your instances.");
});

test("what was known is there at once, while Modrinth is asked", async () => {
  before = all;
  await open();
  expect(table()[3]).toEqual(["Ready to install", "1 of 2", "2 of 2"]);
  expect(asked).toEqual([
    { preset: "mine", asks: false },
    { preset: "mine", asks: true },
  ]);
  await says(about({ "26.4.1": 2, "1.20.1": 2 }, { sodium: [ready("1"), ready("1")], zoomify: [ready("1"), ready("1")] }));
  expect(table()[3]).toEqual(["Ready to install", "2 of 2", "2 of 2"]);
});

test("as long as nothing is known it says so and counts nothing", async () => {
  await open();
  screen.getByText("Asking Modrinth which builds there are");
  expect(table().slice(1)).toEqual([
    ["SODIUM", "…", "…"],
    ["ZOOMIFY", "…", "…"],
    ["Ready to install", "", ""],
  ]);
});

test("without an answer the player can ask again", async () => {
  await open();
  await says({ ...nothing, problem: { code: "network", message: "There is no network." } });
  expect(screen.getAllByRole("alert").map((one) => one.textContent)).toContain("There is no network.");
  expect(table()[1]).toEqual(["SODIUM", "Not checked yet", "Not checked yet"]);
  screen.getByRole("button", { name: "Try again" }).focus();
  await press("Try again");
  expect(asked.filter(({ asks }) => asks)).toHaveLength(2);
  // It stays until there is an answer, so nothing moves away and back.
  screen.getByText("There is no network.");
  screen.getByText("Asking Modrinth which builds there are");
  await says(all);
  expect(screen.queryByText("There is no network.")).toBeNull();
  expect(document.activeElement?.textContent).toBe("The columns are the game versions of your instances.");
  expect(table()[3]).toEqual(["Ready to install", "1 of 2", "2 of 2"]);
});

test("a question that fails says why, with and without an answer from before", async () => {
  const wrong = (message: string): CoreError => ({ code: "storage", message });
  before = wrong("The folder cannot be read.");
  await open();
  await says(wrong("The folder cannot be read."));
  screen.getByText("The folder cannot be read.");
  before = all;
  await press("Try again");
  await says(wrong("The preset is not there."));
  screen.getByText("The preset is not there.");
  expect(screen.queryByText(/^Modrinth did not answer/)).toBeNull();
  expect(table()[3]).toEqual(["Ready to install", "1 of 2", "2 of 2"]);
});

test("an old answer stays without a new one, and a line says that it is old", async () => {
  before = all;
  await open();
  await says({ ...all, problem: { code: "network", message: "There is no network." } });
  screen.getByText("Modrinth did not answer, so there can be newer builds than these.");
  expect(screen.queryByText("There is no network.")).toBeNull();
  expect(table()[3]).toEqual(["Ready to install", "1 of 2", "2 of 2"]);
  await press("Try again");
  await says(all);
  screen.getByText("The columns are the game versions of your instances.");
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
});

test("the numbers of the builds come when the player asks for them", async () => {
  await open();
  await says(about({ "26.4.1": 1 }, { sodium: [ready("0.9.1", "beta")], zoomify: [beta] }));
  expect(table().slice(1, 3)).toEqual([
    ["SODIUM", "Beta"],
    ["ZOOMIFY", "Beta"],
  ]);
  await press("More for Mods");
  await settled(() => fireEvent.click(screen.getByRole("menuitemcheckbox", { name: "Show version numbers" })));
  expect(table().slice(1, 3)).toEqual([
    ["SODIUM", "Beta0.9.1"],
    ["ZOOMIFY", "Beta0.9"],
  ]);
});

test("a mod that Modrinth has no more and a data pack say so", async () => {
  await open(mine({ entries: [entry("sodium"), entry("pack", "datapack")] }));
  const games = about({ "26.4.1": 0 }, { sodium: [{ type: "gone" }] });
  await says({ ...games, entries: [...games.entries, { project: "pack", kind: "datapack", cells: [{ type: "notAMod" }] }] });
  expect(table().slice(1)).toEqual([
    ["SODIUM", "Not on Modrinth"],
    ["PACKData pack", "Left out"],
    ["Ready to install", "0 of 1"],
  ]);
});

test("without an instance, or without a mod, the list has no versions", async () => {
  const names = [["Mod"], ["SODIUM"], ["ZOOMIFY"]];
  await open();
  for (const answer of [about({}, { sodium: [], zoomify: [] }), { ...all, mods: 0 }]) {
    await says(answer);
    expect(table()).toEqual(names);
    expect(screen.queryByText(/^The columns are/)).toBeNull();
    expect(screen.queryByRole("button", { name: "More for Mods" })).toBeNull();
  }
});

test("more versions than fit come in pages", async () => {
  await open();
  const versions = ["26.4", "26.3", "26.2", "26.1", "1.21", "1.20", "1.19"];
  const cells = versions.map((version) => ready(version));
  await says(about(Object.fromEntries(versions.map((version) => [version, 2])), { sodium: cells, zoomify: cells }));
  expect(table()[0]).toEqual(["Mod", ...versions.slice(0, 4)]);
  await press("Next");
  expect(table()[0]).toEqual(["Mod", "1.21", "1.20", "1.19"]);
  expect(table()[1]).toEqual(["SODIUM", "Ready", "Ready", "Ready"]);
  screen.getByText("Versions 5 to 7 of 7");
});

test("a change to the preset asks again, and an answer about the one before is not taken", async () => {
  const change = await open();
  const first = answers[0]!;
  await change(mine({ name: "Another name" }));
  expect(asked).toHaveLength(2);
  await change(mine({ builds: "beta" }));
  expect(asked).toHaveLength(4);
  await says(all);
  await settled(() => first(nothing));
  expect(table()[3]).toEqual(["Ready to install", "1 of 2", "2 of 2"]);
});

test("a version that Fabric does not support says so, and is no problem", async () => {
  const [first, second] = all.games;
  before = {
    ...all,
    games: [first!, { ...second!, ready: null, hasLoader: false }],
    entries: all.entries.map((entry) => ({ ...entry, cells: [entry.cells[0]!, { type: "noLoader" }] })),
  };
  await open();
  await says(before);
  expect(table().slice(1)).toEqual([
    ["SODIUM", "Ready", "No Fabric"],
    ["ZOOMIFY", "No build yet", "No Fabric"],
    ["Ready to install", "1 of 2", ""],
  ]);
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
});

test("a long number goes on after a plus or a minus", async () => {
  await open();
  await says(about({ "26.4.1": 2 }, { sodium: [ready("0.9.1-beta+mc26.4.1")], zoomify: [ready("1")] }));
  await press("More for Mods");
  await settled(() => fireEvent.click(screen.getByRole("menuitemcheckbox", { name: "Show version numbers" })));
  expect(document.querySelector(".preset-number")!.innerHTML).toBe("<span>0.9.1-</span><span><wbr>beta+</span><span><wbr>mc26.4.1</span>");
});

test("the names that did not come are asked for again with the builds", async () => {
  names = undefined;
  await open();
  await says({ ...nothing, problem: { code: "network", message: "There is no network." } });
  expect(table()[1]![0]).toBe("Unknown mod");
  names = (project) => project.toUpperCase();
  await press("Try again");
  expect(table()[1]![0]).toBe("SODIUM");
});

const forAnother = (game: string | null): Cell => ({ type: "forAnother", data: { version: "1.2", stage: "release", game } });

test("resource packs have their order, and say for which version their newest build is", async () => {
  const entries = [entry("sodium"), entry("fancy", "resourcepack"), entry("plain", "resourcepack"), entry("sun", "shaderpack")];
  const changes: PresetChange[] = [];
  const preset = mine({ entries });
  const { rerender } = render(part(preset, "resource-packs", (change) => changes.push(change)));
  await settled();
  const cells = { fancy: [ready("2.0"), forAnother("26.4-rc-1")], plain: [forAnother(null), missing] };
  const packs = Object.entries(cells).map(([project, cells]) => ({ project, kind: "resourcepack" as const, cells }));
  await says({ ...about({ "26.4.1": null, "1.20.1": null }, {}), mods: 1, entries: [...packs, { project: "sun", kind: "shaderpack", cells: [notKnown, notKnown] }] });
  // No row counts them, because every pack is installed.
  expect(table()).toEqual([
    ["Order", "Pack", "26.4.1", "1.20.1"],
    ["1", "FANCY", "Ready", "For 26.4-rc-1"],
    ["2", "PLAIN", "For another version", "No build yet"],
  ]);
  // Of these packs everything is known.
  screen.getByText("The columns are the game versions of your instances.");
  screen.getByText("When two packs change the same texture, the one higher in the list wins.");
  screen.getByText(/^Every pack is installed\./);
  expect(screen.getByRole("link", { name: "Browse packs" }).getAttribute("href")).toBe("#/add-to-preset/mine/resource-packs");

  await press("Move FANCY up");
  expect(changes).toEqual([]);
  const down = screen.getByRole("button", { name: "Move FANCY down" });
  down.focus();
  await press("Move FANCY down");
  expect(changes).toEqual([{ type: "move", data: { project: "fancy", kind: "resourcepack", isUp: false } }]);
  await settled(() => rerender(part(mine({ entries: [entries[0]!, entries[2]!, entries[1]!, entries[3]!] }), "resource-packs")));
  expect(table().map((row) => row[1])).toEqual(["Pack", "PLAIN", "FANCY"]);
  expect(document.activeElement).toBe(down);
  screen.getByText("FANCY is 2 of 2");
  // Another order is no reason to ask again.
  expect(asked).toHaveLength(2);
});

test("beside the order of the packs three versions have room", async () => {
  render(part(mine({ entries: [entry("fancy", "resourcepack")] }), "resource-packs"));
  await settled();
  const cells = [ready("1"), ready("1"), ready("1"), missing];
  await says({ ...about({ "26.4": null, "26.3": null, "26.2": null, "26.1": null }, {}), entries: [{ project: "fancy", kind: "resourcepack", cells }] });
  expect(table()[0]).toEqual(["Order", "Pack", "26.4", "26.3", "26.2"]);
  screen.getByText("Versions 1 to 3 of 4");
});

test("of the shader packs the first is the one in use", async () => {
  render(part(mine({ entries: [entry("sun", "shaderpack"), entry("mist", "shaderpack")] }), "shader-packs"));
  await settled();
  expect(table()[1]![1]).toBe("SUNWill be in use");
  expect(table()[2]![1]).toBe("MIST");
  screen.getByText("Shader packs need Iris. When an instance does not have it, Apply offers to add it.");
  expect(screen.queryByText(/change the same texture/)).toBeNull();
});

test("a part without anything offers to add something", async () => {
  render(part(mine(), "shader-packs"));
  await settled();
  screen.getByText("No shader packs in this preset yet. They need the mod Iris, which Apply offers to add.");
  screen.getByRole("link", { name: "Browse packs" });
  expect(screen.queryByRole("table")).toBeNull();
  expect(screen.getAllByRole("link").map((one) => one.textContent).slice(0, 4)).toEqual(["Mods 2", "Resource packs", "Shader packs", "Settings"]);
});
