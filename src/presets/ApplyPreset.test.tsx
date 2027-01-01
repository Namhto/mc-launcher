import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import type { Begun, CoreError, Instance, PlannedMod, PackResult, PlannedResult, PresetPlanSeen, PresetSeen, SeenPack, Task } from "../core/bindings";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { iconsInTests } from "../parts/icons-in-tests";
import { ApplyPreset } from "./ApplyPreset";
import { FOLLOWS_NOTHING, NO_JAVA } from "./java-in-tests";
import { lastApplied, setLastApplied } from "./lastApplied";

const wrong = (message: string): CoreError => ({ code: "storage", message });

const mod = (name: string, result: PlannedResult = { type: "ready", data: { isAnother: false } }, more: Partial<PlannedMod> = {}): PlannedMod => ({ project: name.toLowerCase(), name, kind: "mod", version: "1.0", bytes: 1024 * 1024, result, isOptional: false, ...more });
const planOf = (mods: PlannedMod[], more: Partial<PresetPlanSeen> = {}): PresetPlanSeen => ({ game: "26.4.1", mods, removed: [], problems: [], torn: [], files: mods.length, bytes: 1024 * 1024 * mods.length, changes: true, addsFabric: false, wakes: 0, links: null, token: "one", packs: [], sortsPacks: false, packsGoAbove: false, turnedOff: [], isPlain: false, ...more });
const pack = (name: string, result: PackResult = { type: "ready" }, more: Partial<SeenPack> = {}): SeenPack => ({ project: name.toLowerCase(), name, kind: "resource", version: "2.0", bytes: result.type === "ready" || result.type === "forAnother" ? 2 * 1024 * 1024 : null, result, isOptional: false, ...more });
const preset = (id: string, more: Partial<PresetSeen> = {}): PresetSeen => ({ id, name: `Name of ${id}`, builds: "release", java: NO_JAVA, entries: [{ project: "a", kind: "mod", short: "a" }], fabric: "needed", brings: true, ...more });
const instance = (id: string, more: Partial<Instance> = {}): Instance => ({ id, name: `The ${id}`, game: { version: "26.4.1", type: "release" }, loader: { kind: "fabric", version: "0.20.1" }, worlds: 0, mods: 0, resourcePacks: 0, shaderPacks: 0, packInGame: false, lastPlayed: null, java: {}, installed: true, colour: "green", presets: [], modpack: false, ...more });
const task = (more: Partial<Task> = {}): Task => ({ id: 7, title: "The modded: applying Name of mine", instance: { id: "modded", work: "apply", project: null }, state: { type: "running" }, stage: "Downloading", percent: 40, doneBytes: null, totalBytes: null, ended: null, ending: null, ...more });

let presets: PresetSeen[];
let instances: Instance[];
/** The versions of the game that Fabric does not support. */
let withoutFabric: string[];
/** Why the core has only an old answer about Fabric, and when it has one. */
let oldFabric: CoreError | null;
let fabricComes: Promise<void> | undefined;
let plan: (skipped: string[]) => PresetPlanSeen | CoreError | Promise<PresetPlanSeen>;
let begins: Begun | CoreError;
/** For which instance, preset and skipped mods the core was asked what will happen. */
let looked: unknown[];
let applied: unknown[];
/** The projects whose page was opened. */
let pages: string[];

function fail(answer: CoreError): never {
  // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
  throw answer;
}

beforeEach(() => {
  setLastApplied(undefined);
  presets = [preset("mine"), preset("other")];
  instances = [instance("modded"), instance("plain", { loader: null }), instance("second")];
  plan = () => planOf([mod("Sodium")]);
  withoutFabric = [];
  oldFabric = null;
  fabricComes = undefined;
  begins = { type: "task", data: 7 };
  looked = [];
  applied = [];
  pages = [];
  window.location.hash = "#/apply-preset/mine";
  const icons = iconsInTests();
  mockIPC(async (command, args) => {
    const given = args as { instance: string; preset: string; skipped: string[] };
    if (command === "icons") return icons.answer(args);
    if (command === "tasks") return [];
    if (command === "presets") return { all: presets, unusable: [] };
    if (command === "instances") return { all: instances, unusable: [] };
    if (command === "fabric_versions") {
      await fabricComes;
      const isWithout = withoutFabric.includes((args as { game: string }).game);
      return { support: isWithout ? { type: "notSupported" } : { type: "supported", data: { usual: "0.20.1", all: [] } }, problem: oldFabric };
    }
    if (command === "plan_preset") {
      looked.push([given.instance, given.preset, ...given.skipped]);
      const answer = await plan(given.skipped);
      return "code" in answer ? fail(answer) : answer;
    }
    if (command === "apply_preset") {
      applied.push(args);
      return "code" in begins ? fail(begins) : begins;
    }
    if (command === "open_mod_page") pages.push((args as { project: string }).project);
    return null;
  }, { shouldMockEvents: true });
});

const settled = (action: () => unknown = () => {}) =>
  act(async () => {
    action();
    await new Promise((done) => setTimeout(done, 5));
  });
const open = async (from: { preset?: string; isFromList?: boolean; instance?: string; chosen?: string } = { preset: "mine" }) => {
  render(<ApplyPreset {...from} heading={createRef()} />);
  await settled();
};
const press = (name: string | RegExp) => settled(() => fireEvent.click(screen.getByRole("button", { name })));
const send = (more?: Partial<Task>) => settled(() => emit("core-event", { type: "task", data: task(more) }));
const clear = () => settled(() => emit("core-event", { type: "tasksGone", data: [7] }));
const box = (name: string) => screen.getByRole("combobox", { name });
/** The lines of "What will happen". */
const lines = () => [...screen.getByRole("region", { name: "What will happen" }).querySelectorAll(".row")].map((row) => [row.querySelector(".row-name")!.textContent, row.querySelector(".row-line")?.textContent]);
/** The rows of the full list, without its head. */
const table = () => {
  const list = document.querySelector("table")!;
  return within(list).getAllByRole("row", { hidden: true }).slice(1).map((row) => [...row.children].map((cell) => cell.textContent));
};

test("the plan says in a few lines what will happen, and each mod is one step deeper", async () => {
  plan = () =>
    planOf(
      [
        mod("Sodium"),
        mod("Iris"),
        mod("Mod Menu", { type: "unfinished", data: { stage: "beta" } }, { version: "22.0.0-rc.3" }),
        mod("Zoomify", { type: "missing", data: { newestGame: "26.3" } }, { version: null, bytes: null }),
        mod("BetterF3", { type: "missing", data: { newestGame: null } }, { version: null, bytes: null }),
        mod("Text Placeholder API", { type: "added", data: { neededBy: "Mod Menu", isThere: false } }),
      ],
      { files: 4, bytes: 13 * 1024 * 1024 },
    );
  await open();
  screen.getByRole("heading", { level: 1, name: "Apply Name of mine" });
  screen.getByText("You see what will happen before anything changes.");
  expect(lines()).toEqual([
    ["2 mods are ready", "Each one has a build for 26.4.1."],
    ["Mod Menu has only a beta for 26.4.1", "Version 22.0.0-rc.3."],
    ["1 library is added for you", "Text Placeholder API, which Mod Menu needs."],
    ["2 mods are left out", "Zoomify, BetterF3 have no build for 26.4.1 yet."],
  ]);
  screen.getByText("4 files, 13 MB to download.");
  screen.getByRole("button", { name: "Install 4 mods" });

  expect(document.querySelector("details")!.open).toBe(false);
  screen.getByText("All 6 entries");
  expect(table()).toEqual([
    ["Sodium", "1.0", "1.0 MB", "Ready"],
    ["Iris", "1.0", "1.0 MB", "Ready"],
    ["Mod Menu", "22.0.0-rc.3", "1.0 MB", "Beta"],
    ["Zoomify", "Newest is for 26.3", "", "Left out"],
    ["BetterF3", "No build", "", "Left out"],
    ["Text Placeholder API", "1.0", "1.0 MB", "Added for Mod Menu"],
  ]);
  expect(applied).toEqual([]);
});

test("what is not a new mod has a line of its own", async () => {
  plan = () =>
    planOf(
      [
        mod("Another", { type: "ready", data: { isAnother: true } }),
        mod("Changed", { type: "changed", data: { from: "0.9" } }),
        mod("There", { type: "there" }),
        mod("Off", { type: "turnedOn" }),
        mod("Library", { type: "added", data: { neededBy: "Changed", isThere: true } }),
        mod("Gone", { type: "gone" }, { version: null, bytes: null }),
        mod("Pack", { type: "notAMod" }, { version: null, bytes: null }),
      ],
      {
        removed: [{ project: "old", name: "Old" }],
        torn: [
          { what: { project: "lib", name: "Lib" }, wantedBy: [{ project: "x", name: "X" }], isNamedByThePreset: true },
          { what: { project: "lob", name: "Lob" }, wantedBy: [{ project: "x", name: "X" }, { project: "y", name: "Y" }], isNamedByThePreset: false },
        ],
        problems: [{ type: "unfinished", data: { needed: { project: "deep", name: "Deep" }, stage: "alpha" } }],
      },
    );
  await open();
  expect(lines()).toEqual([
    ["1 mod comes in another version", "The preset names a version that is not for 26.4.1: Another"],
    ["1 mod gets the version that the preset names", "Changed"],
    ["2 mods are turned on", "Off, Library"],
    ["1 mod is there already", "It stays as it is."],
    ["1 mod goes away", "Old came with this preset, which does not need it any more."],
    ["1 mod is not on Modrinth any more", "Gone"],
    ["1 data pack is left out", "Data packs cannot be installed with a preset yet."],
    ["Deep has only an alpha for 26.4.1", "Another mod needs it, so it comes along."],
    ["Two versions of Lib are asked for", "The one that the preset names comes. Others name another one: X"],
    ["Two versions of Lob are asked for", "The newer one comes. These mods name one: X, Y"],
  ]);
  expect(table().map(([name, , , result]) => [name, result])).toEqual([
    ["Another", "Another version"],
    ["Changed", "Was 0.9"],
    ["There", "There already"],
    ["Off", "Turned on"],
    ["Library", "Turned on for Changed"],
    ["Gone", "Left out"],
    ["Pack", "Left out"],
    ["Old", "Goes away"],
  ]);
});

test("the player decides about a beta and about an optional mod, and the plan follows", async () => {
  plan = (skipped) =>
    planOf(
      [
        mod("Alpha", skipped.includes("alpha") ? { type: "skipped", data: { stage: "alpha", neededBy: null } } : { type: "unfinished", data: { stage: "alpha" } }),
        mod("Extra", skipped.includes("extra") ? { type: "skipped", data: { stage: null } } : undefined, { isOptional: true }),
      ],
      { files: 2 - skipped.length, changes: skipped.length < 2, token: `without ${skipped.join()}` },
    );
  await open();
  expect(entriesOf(box("Alpha"))).toEqual(["Install the alpha", "Skip it for now"]);
  choose(box("Alpha"), "Skip it for now");
  await settled();
  expect(looked.at(-1)).toEqual(["modded", "mine", "alpha"]);
  // Its line stays, so that the player can take it back.
  expect(lines().map(([name]) => name)).toEqual(["Alpha has only an alpha for 26.4.1", "Extra is optional"]);
  expect(table().map((row) => row[3])).toEqual(["Skipped", "Ready"]);

  await press("Install 1 mod");
  expect(applied).toEqual([{ instance: "modded", preset: "mine", skipped: ["alpha"], token: "without alpha" }]);
});

test("without anything to install there is no main button", async () => {
  plan = (skipped) => planOf([mod("Extra", skipped.length > 0 ? { type: "skipped", data: { stage: null } } : undefined, { isOptional: true })], { files: 1 - skipped.length, changes: skipped.length === 0 });
  await open();
  choose(box("Extra"), "Skip it for now");
  await settled();
  screen.getByText("Nothing to download.");
  expect(screen.queryByRole("button", { name: /Install|Apply/ })).toBeNull();
  choose(box("Extra"), "Install it");
  await settled();
  screen.getByRole("button", { name: "Install 1 mod" });
});

test("an instance that has everything says so in one line", async () => {
  plan = () => planOf([mod("Sodium", { type: "there" })], { files: 0, bytes: 0, changes: false });
  await open();
  expect(lines()).toEqual([["This instance has everything that the preset gives", "There is nothing to install."]]);
});

test("an instance that has every mod can still get the preset, and with it the Java settings", async () => {
  const there = mod("Sodium", { type: "there" });
  plan = () => planOf([there], { files: 0, bytes: 0, links: { ...FOLLOWS_NOTHING, isSaid: true, memoryMb: 6144, gc: "zgc", count: 2 } });
  await open();
  expect(lines()).toEqual([
    ["This instance has all mods of the preset", "There is nothing to install."],
    ["Java settings", "The instance follows these until you set its own: 6 GB for the game, ZGC as garbage collector, 2 extra options."],
  ]);
  await press("Apply");
  expect(applied).toHaveLength(1);
  cleanup();
  setLastApplied(undefined);

  plan = () => planOf([there], { files: 0, bytes: 0, links: FOLLOWS_NOTHING });
  await open();
  expect(lines()).toEqual([["This instance has all mods of the preset", "Apply notes that it uses the preset."]]);
});

test("a preset with Java settings alone can be applied", async () => {
  presets = [preset("mine", { entries: [], java: { ...NO_JAVA, options: "-server", count: 1 }, fabric: "nothing" })];
  plan = () => planOf([], { links: { ...FOLLOWS_NOTHING, isSaid: true, count: 1, off: 2 } });
  await open();
  expect(lines()).toEqual([["Java settings", "The instance follows these until you set its own: 1 extra option. 2 options stay off, because they may do more than tune Java."]]);
  expect(document.querySelector("table")).toBeNull();
  // The settings show what changed, and there is no mod to see.
  await press("Apply");
  await send({ state: { type: "finished" }, stage: "Name of mine is applied", ending: 1 });
  expect(window.location.hash).toBe("#/instance/modded/settings");
});

test("settings that the instance has from elsewhere stay, and the plan does not promise others", async () => {
  plan = () => planOf([mod("Sodium")], { links: { ...FOLLOWS_NOTHING, isSaid: true } });
  await open();
  expect(lines()).toContainEqual(["Java settings", "What this instance has stays as it is."]);
});

test("mods that only go away or are turned on need no download", async () => {
  plan = () => planOf([mod("Sodium", { type: "turnedOn" })], { files: 0, bytes: 0 });
  await open();
  await press("Apply");
  expect(applied).toHaveLength(1);
});

test("the install is followed on the screen, and then the mods of the instance are shown", async () => {
  await open();
  await press("Install 1 mod");
  await send();
  screen.getByRole("button", { name: /^Applying/ });
  expect(screen.queryByRole("button", { name: "Install 1 mod" })).toBeNull();
  expect(window.location.hash).toBe("#/apply-preset/mine");
  await send({ state: { type: "finished" }, ending: 1 });
  expect(window.location.hash).toBe("#/instance/modded/mods");
});

test("a failure is said on the screen, and what will happen is found out anew", async () => {
  await open();
  await press("Install 1 mod");
  await send();
  expect(looked).toHaveLength(1);
  await send({ state: { type: "failed", error: wrong("The disk is full.") }, ending: 1 });
  screen.getByText("The disk is full.");
  expect(looked).toHaveLength(2);
  expect(window.location.hash).toBe("#/apply-preset/mine");
  // And the player can try it once more.
  await press("Install 1 mod");
  expect(applied).toHaveLength(2);
});

test("what the core refuses is said, and nothing begins", async () => {
  begins = wrong("Something about these mods has changed meanwhile.");
  await open();
  await press("Install 1 mod");
  screen.getByText("Something about these mods has changed meanwhile.");
  screen.getByRole("button", { name: "Install 1 mod" });
  expect(looked).toHaveLength(2);
});

test("while the plan is worked out anew, nothing can be begun with the old one", async () => {
  await open();
  let answer: (plan: PresetPlanSeen) => void = () => {};
  plan = () => new Promise((done) => (answer = done));
  choose(box("Apply to"), "The second");
  await settled();
  screen.getByText("Looking at what the preset gives");
  expect(screen.queryByRole("button", { name: /Install/ })).toBeNull();
  await settled(() => answer(planOf([mod("Sodium")])));
  await press("Install 1 mod");
  expect(applied).toMatchObject([{ instance: "second" }]);
});

test("a plan that cannot be worked out says why, and can be asked for again", async () => {
  plan = () => wrong("Modrinth is busy.");
  await open();
  screen.getByText("Modrinth is busy.");
  plan = () => planOf([mod("Sodium")]);
  await press("Try again");
  expect(lines()).toHaveLength(1);
  expect(screen.queryByText("Modrinth is busy.")).toBeNull();
});

test("every instance can be chosen, and the way back leads to where the player was", async () => {
  await open();
  expect(entriesOf(box("Apply to"))).toEqual(["The modded", "The plain Vanilla. The preset adds Fabric.", "The second"]);
  // A new one can have it as well.
  expect(screen.getByRole("link", { name: "New instance" }).getAttribute("href")).toBe("#/new-with-preset/mine");
  expect(screen.queryByRole("combobox", { name: "Preset" })).toBeNull();
  expect(screen.getByRole("link", { name: "Name of mine" }).getAttribute("href")).toBe("#/preset/mine");
  expect(screen.getByRole("link", { name: "Cancel" }).getAttribute("href")).toBe("#/preset/mine");
});

test("from the list of the presets the way back leads there again", async () => {
  await open({ preset: "mine", isFromList: true });
  expect(screen.getByRole("link", { name: "Presets" }).getAttribute("href")).toBe("#/presets");
  expect(screen.getByRole("link", { name: "Cancel" }).getAttribute("href")).toBe("#/presets");
  expect(screen.queryByRole("combobox", { name: "Preset" })).toBeNull();
});

test("the first choice is an instance that lacks the preset, and with Fabric if there is one", async () => {
  const has = { presets: ["mine"] };
  const plain = { loader: null };
  for (const [all, first] of [
    [[instance("a", has), instance("b", plain), instance("c")], "c"],
    [[instance("a", has), instance("b", plain)], "b"],
    [[instance("a", has), instance("b", has)], "a"],
  ] as const) {
    instances = [...all];
    await open();
    expect(looked).toEqual([[first, "mine"]]);
    looked = [];
    cleanup();
  }
  // Java settings alone need no Fabric.
  presets = [preset("mine", { entries: [], java: { ...NO_JAVA, memoryMb: 6144 }, fabric: "nothing" })];
  instances = [instance("a", has), instance("b", plain), instance("c")];
  await open();
  expect(looked).toEqual([["b", "mine"]]);
  expect(entriesOf(box("Apply to"))).toEqual(["The a Has this preset already.", "The b", "The c"]);
});

test("an instance whose version Fabric does not support cannot be chosen, and says why", async () => {
  const old = { loader: null, game: { version: "1.0", type: "release" as const } };
  withoutFabric = ["1.0"];
  instances = [instance("old", old), instance("plain", { loader: null }), instance("has", { presets: ["mine"] })];
  await open();
  // The first one that lacks the preset is no choice.
  expect(looked).toEqual([["plain", "mine"]]);
  expect(entriesOf(box("Apply to"))).toEqual(["The old Fabric does not support 1.0.", "The plain Vanilla. The preset adds Fabric.", "The has Has this preset already."]);
  expect(screen.getAllByRole("option")[0]!.getAttribute("aria-disabled")).toBe("true");
  cleanup();

  // Without another one the reason stands in place of the plan, and a new instance is the way on.
  looked = [];
  instances = [instance("old", old)];
  await open();
  screen.getByText("Fabric does not support 1.0. A preset with mods needs it.");
  expect(looked).toEqual([]);
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  screen.getByRole("link", { name: "New instance" });
  cleanup();

  // An answer of before can be too old for that.
  oldFabric = { code: "network", message: "Fabric cannot be reached." };
  await open();
  expect(looked).toEqual([["old", "mine"]]);
  cleanup();

  // Java settings alone need no Fabric.
  looked = [];
  oldFabric = null;
  presets = [preset("mine", { entries: [], java: { ...NO_JAVA, memoryMb: 6144 }, fabric: "nothing" })];
  await open();
  expect(looked).toEqual([["old", "mine"]]);
});

test("shader packs want Fabric for Iris, and come without it too", async () => {
  presets = [preset("mine", { entries: [{ project: "sun", kind: "shaderpack", short: null }], fabric: "used" })];
  withoutFabric = ["1.0"];
  instances = [instance("old", { loader: null, game: { version: "1.0", type: "release" } }), instance("plain", { loader: null })];
  await open();
  expect(looked).toEqual([["plain", "mine"]]);
  expect(entriesOf(box("Apply to"))).toEqual(["The old Iris needs Fabric, which does not support 1.0", "The plain Vanilla. The preset adds Fabric."]);
  choose(box("Apply to"), "The old Iris needs Fabric, which does not support 1.0");
  await settled();
  expect(looked.at(-1)).toEqual(["old", "mine"]);
});

test("while Fabric is asked about Vanilla instances, the screen says that it is looking", async () => {
  let come = () => {};
  fabricComes = new Promise((done) => (come = done));
  instances = [instance("plain", { loader: null })];
  await open();
  screen.getByText("Looking at what the preset gives");
  expect(looked).toEqual([]);
  await settled(come);
  expect(looked).toEqual([["plain", "mine"]]);
});

test("who comes back to the choice finds the preset that they had chosen", async () => {
  presets = [preset("mine"), preset("other")];
  instances = [instance("second")];
  await open({ instance: "second", chosen: "other" });
  screen.getByRole("heading", { name: "Apply a preset" });
  expect(looked).toEqual([["second", "other"]]);
  expect(box("Preset").textContent).toContain("other");
});

test("the choice stays when the instance has the preset", async () => {
  await open();
  instances = [instance("modded", { presets: ["mine"] }), instance("second")];
  await settled(() => fireEvent.focus(window));
  expect(box("Apply to").textContent).toBe("The modded");
});

test("a Vanilla instance is told that it gets Fabric", async () => {
  plan = () => planOf([mod("Sodium", { type: "there" })], { addsFabric: true, wakes: 2, files: 0 });
  await open({ preset: "mine", instance: "plain" });
  expect(lines()[0]).toEqual(["Fabric is added", "This instance is Vanilla, and mods need Fabric. Its worlds, settings and packs stay as they are."]);
  // The preset has nothing else to do there, and that is not nothing.
  expect(lines().slice(1)).toEqual([
    ["2 other mods load as well", "They are in the folder of this instance already, and did nothing without Fabric."],
    ["1 mod is there already", "It stays as it is."],
  ]);
  await press("Apply");
  expect(applied).toEqual([{ instance: "plain", preset: "mine", skipped: [], token: "one" }]);
});

test("from an instance the player chooses the preset", async () => {
  await open({ instance: "second" });
  screen.getByRole("heading", { level: 1, name: "Apply a preset" });
  expect(looked).toEqual([["second", "mine"]]);
  choose(box("Preset"), "Name of other");
  await settled();
  expect(looked.at(-1)).toEqual(["second", "other"]);
  expect(screen.getByRole("link", { name: "The second" }).getAttribute("href")).toBe("#/instance/second/mods");
  // From a new instance the way leads back to this one as well.
  expect(screen.getByRole("link", { name: "New instance" }).getAttribute("href")).toBe("#/new-in-place-of/second/other");
});

test("an instance that was made to have a preset gets this one", async () => {
  await open({ preset: "mine", instance: "modded" });
  screen.getByRole("heading", { level: 1, name: "Apply Name of mine" });
  expect(screen.queryByRole("combobox", { name: "Preset" })).toBeNull();
  expect(box("Apply to").textContent).toBe("The modded");
  expect(screen.queryByRole("link", { name: "New instance" })).toBeNull();
  for (const name of ["The modded", "Cancel"]) expect(screen.getByRole("link", { name }).getAttribute("href")).toBe("#/instance/modded/mods");
});

test("without what it needs the screen says where to get it", async () => {
  instances = [];
  await open();
  screen.getByText("You have no instance yet. A new one can begin with this preset.");
  // The preset goes along.
  expect(screen.getByRole("link", { name: "New instance" }).getAttribute("href")).toBe("#/new-with-preset/mine");
  expect(looked).toEqual([]);
});

test("without a preset the way leads to the presets", async () => {
  presets = [];
  await open({ instance: "modded" });
  expect(screen.getByRole("link", { name: "Go to the presets" }).getAttribute("href")).toBe("#/presets");
});

test("a preset or an instance that is gone is not replaced by another one", async () => {
  await open({ preset: "gone" });
  expect(looked).toEqual([]);
  expect(screen.queryByRole("region", { name: "What will happen" })).toBeNull();
});

test("an old library alone that is turned off is something to do", async () => {
  plan = () => planOf([mod("Sodium", { type: "there" })], { files: 0, bytes: 0, turnedOff: ["Sodium"] });
  await open();
  expect(lines()).toEqual([
    ["1 mod for another game version is turned off", "Sodium has a build for 26.4.1, which takes its place."],
    ["1 mod is there already", "It stays as it is."],
  ]);
  screen.getByRole("button", { name: "Apply" });
});

test("an empty preset leads to its mods", async () => {
  presets = [preset("mine", { entries: [], fabric: "nothing", brings: false })];
  await open();
  expect(screen.getByRole("link", { name: "Add mods" }).getAttribute("href")).toBe("#/add-to-preset/mine/mods");
  expect(looked).toEqual([]);
});

test("what came of the install stays there when the player clears the tray", async () => {
  await open();
  await press("Install 1 mod");
  await send();
  await send({ state: { type: "failed", error: wrong("The disk is full.") }, ending: 1 });
  await clear();
  screen.getByText("The disk is full.");
  // It is said here, so the tab with the mods does not say it once more.
  expect(lastApplied()).toBeUndefined();
  screen.getByRole("button", { name: "Install 1 mod" });
  begins = { type: "task", data: 8 };
  await press("Install 1 mod");
  expect(applied).toHaveLength(2);
  expect(screen.queryByText("The disk is full.")).toBeNull();
});

test("an install that the player has stopped is no problem", async () => {
  await open();
  await press("Install 1 mod");
  await send();
  await send({ state: { type: "cancelled" }, ending: 1 });
  expect(screen.getByText("Cancelled by you. No half file was left behind.").closest("[role=status]")).not.toBeNull();
  screen.getByRole("button", { name: "Install 1 mod" });
});

test("a player who comes back finds the install that goes on, and is led to the mods when it is done", async () => {
  await open();
  await press("Install 1 mod");
  cleanup();
  window.location.hash = "#/apply-preset/mine";
  await open();
  await send();
  screen.getByRole("button", { name: /^Applying/ });
  expect(screen.queryByRole("button", { name: /^Install/ })).toBeNull();
  await send({ state: { type: "finished" }, ending: 1 });
  expect(window.location.hash).toBe("#/instance/modded/mods");
});

test("while another preset is applied to the instance nothing can begin, and the player stays", async () => {
  await open();
  await send();
  screen.getByRole("button", { name: /^Applying/ });
  await send({ state: { type: "finished" }, ending: 1 });
  // The plan is another one then.
  expect(looked).toHaveLength(2);
  screen.getByRole("button", { name: "Install 1 mod" });
  expect(window.location.hash).toBe("#/apply-preset/mine");
});

test("the keyboard stays on the screen when the button that it was on goes away", async () => {
  const heading = createRef<HTMLHeadingElement>();
  render(<ApplyPreset preset="mine" heading={heading} />);
  await settled();
  const button = screen.getByRole("button", { name: "Install 1 mod" });
  button.focus();
  plan = () => planOf([mod("Sodium", { type: "there" })], { files: 0, bytes: 0, changes: false });
  begins = wrong("Something about these mods has changed meanwhile.");
  await press("Install 1 mod");
  expect(screen.queryByRole("button", { name: /Install/ })).toBeNull();
  expect(document.activeElement).toBe(heading.current);
});

test("a skipped mod that another one needs says so, once", async () => {
  plan = () =>
    planOf([mod("Library", { type: "skipped", data: { stage: "beta", neededBy: "Sodium" } }), mod("Sodium")], {
      problems: [{ type: "unfinished", data: { needed: { project: "library", name: "Library" }, stage: "beta" } }],
    });
  await open();
  expect(lines()).toEqual([
    ["1 mod is ready", "It has a build for 26.4.1."],
    ["Library has only a beta for 26.4.1", "Sodium needs it, so it comes all the same."],
  ]);
  expect(table()[0]!.at(-1)).toBe("Added for Sodium");
});

test("each mod leads to its page, except one that has none any more", async () => {
  plan = () => planOf([mod("Sodium"), mod("Old", { type: "gone" })]);
  await open();
  const links = [...document.querySelectorAll("table [role=link]")];
  expect(links.map((link) => link.getAttribute("aria-label"))).toEqual(["Open the page of Sodium on Modrinth"]);
  await settled(() => fireEvent.click(links[0]!));
  expect(pages).toEqual(["sodium"]);
});

test("a failure that is tried again from the tray is over, and the player is led to the mods at the end", async () => {
  await open();
  await press("Install 1 mod");
  await send();
  await send({ state: { type: "failed", error: wrong("The disk is full.") }, ending: 1 });
  await send();
  expect(screen.queryByText("The disk is full.")).toBeNull();
  screen.getByRole("button", { name: /^Applying/ });
  await send({ state: { type: "failed", error: wrong("There is no network.") }, ending: 2 });
  screen.getByText("There is no network.");
  await send();
  await send({ state: { type: "finished" }, ending: 3 });
  expect(window.location.hash).toBe("#/instance/modded/mods");
  expect(lastApplied()).toEqual({ task: 7, instance: "modded", preset: "mine" });
});

test("the packs of a preset are told apart from its mods, and one for another version can be left out", async () => {
  presets = [preset("mine", { entries: [{ project: "sodium", kind: "mod", short: null }, { project: "fancy", kind: "resourcepack", short: null }] })];
  plan = (skipped) => {
    const old = pack("Old", skipped.includes("old") ? { type: "skipped", data: { isForAnother: true, game: "1.20.1" } } : { type: "forAnother", data: { game: "1.20.1" } });
    const packs = [pack("Fancy"), old, pack("Here", { type: "there" }), pack("Off", { type: "turnedOn" }), pack("Lost", { type: "gone" }), pack("Odd", { type: "missing" })];
    return planOf([mod("Sodium")], { packs, sortsPacks: true, files: skipped.length > 0 ? 2 : 3 });
  };
  await open();
  await screen.findByText("1 pack is ready");
  expect(lines().map((all) => all.join(" "))).toEqual([
    "1 mod is ready It has a build for 26.4.1.",
    "1 pack is ready Fancy",
    "Old has no build for 26.4.1 Its newest one is for 1.20.1.",
    "1 pack is turned on Off",
    "1 pack is there already It stays as it is.",
    "The resource packs get the order of the preset They go above the others of this instance.",
    "1 pack is left out Odd has no file that the game can read.",
    "1 pack is not on Modrinth any more Lost",
  ]);
  screen.getByRole("button", { name: "Install 3 files" });
  choose(box("Old"), "Skip it for now");
  await settled();
  expect(looked.at(-1)).toEqual(["modded", "mine", "old"]);
  // It stays where it was, so that the player can change their mind.
  screen.getByText("Old has no build for 26.4.1");
  screen.getByRole("button", { name: "Install 2 files" });
});

test("shader packs without Iris offer to add it", async () => {
  presets = [preset("mine", { entries: [{ project: "sun", kind: "shaderpack", short: null }], fabric: "used" })];
  const sun = pack("Sun", { type: "ready" }, { kind: "shader" });
  plan = (skipped) => planOf([], { packs: [sun], shader: "Sun", files: skipped.length > 0 ? 1 : 2, iris: skipped.length > 0 ? { type: "skipped", data: { project: "iris" } } : { type: "comes", data: { project: "iris", version: "1.9", stage: "release", bytes: 1024 } } });
  await open();
  await screen.findByText("Shader packs need the mod Iris");
  expect(lines().map((all) => all.join(" "))).toEqual(["Shader packs need the mod Iris Without Iris, the game ignores them.", "1 pack is ready Sun", "Sun becomes the shader pack in use The others stay in the list."]);
  screen.getByRole("button", { name: "Install 2 files" });
  choose(box("Iris"), "Skip it for now");
  await settled();
  expect(looked.at(-1)).toEqual(["modded", "mine", "iris"]);
  screen.getByText("Shader packs need the mod Iris");
  screen.getByText("Sun is the shader pack in use once Iris is there");
  choose(box("Iris"), "Add Iris");
  await settled();
  choose(box("Iris"), "Skip it for now");
  await settled();
  // What is left are packs alone, and the player sees them where they are.
  await settled(() => fireEvent.click(screen.getByRole("button", { name: "Install 1 pack" })));
  await send({ state: { type: "finished" }, stage: "Name of mine is applied" });
  expect(window.location.hash).toBe("#/instance/modded/shader-packs");
});

test("Iris that is there but off, or for another version, is named before anything happens", async () => {
  const comes = { project: "iris", version: null, stage: null, bytes: null };
  plan = () => planOf([], { packs: [pack("Sun", { type: "there" }, { kind: "shader" })], files: 0, iris: { type: "comes", data: comes }, turnedOff: ["Iris", "Sodium"] });
  await open();
  await screen.findByText("Shader packs need the mod Iris");
  screen.getByText("2 mods for another game version are turned off");
  screen.getByText("Iris, Sodium have builds for 26.4.1, which take their place.");
  fireEvent.click(screen.getByText("All 4 entries"));
  expect(table().filter(([, , , result]) => result === "Old one turned off").map(([name]) => name)).toEqual(["Iris", "Sodium"]);
  expect(box("Iris").textContent).toContain("Turn on Iris");
});

test("an Iris of the preset that is left out is decided about in one place", async () => {
  const skipped = mod("Iris", { type: "skipped", data: { stage: null, neededBy: null } }, { project: "iris", isOptional: true });
  plan = () => planOf([skipped], { packs: [pack("Sun", { type: "ready" }, { kind: "shader" })], files: 1, iris: { type: "skipped", data: { project: "iris" } } });
  await open();
  await screen.findByText("Shader packs need the mod Iris");
  expect(screen.getAllByRole("combobox", { name: "Iris" })).toHaveLength(1);
});

test.each([
  [{ type: "noBuild" }, "Iris has no build for 26.4.1 yet"],
  [{ type: "noFabric" }, "Iris needs Fabric, which does not support 26.4.1"],
] as const)("shader packs come also where Iris cannot: %o", async (iris, words) => {
  plan = () => planOf([], { packs: [pack("Sun", { type: "ready" }, { kind: "shader" })], shader: "Sun", files: 1, iris });
  await open();
  await screen.findByText(words);
  screen.getByText("Sun is the shader pack in use once Iris is there");
  screen.getByText("The shader packs come all the same, and the game ignores them.");
  screen.getByRole("button", { name: "Install 1 pack" });
});

test("resource packs that go above those of the player are named, also when they are there", async () => {
  plan = () => planOf([], { packs: [pack("Fancy", { type: "there" })], files: 0, packsGoAbove: true });
  await open();
  await screen.findByText("The resource packs go above the others of this instance");
  expect(lines().map((all) => all.join(" "))).toEqual([
    "1 pack is there already It stays as it is.",
    "The resource packs go above the others of this instance When two packs change the same texture, the one higher in the list wins.",
  ]);
});

test("an instance with all of it has nothing to install", async () => {
  plan = () => planOf([mod("Sodium", { type: "there" })], { packs: [pack("Fancy", { type: "there" })], files: 0, changes: false });
  await open();
  await screen.findByText("This instance has everything that the preset gives");
  expect(lines().map((all) => all.join(" "))).toHaveLength(1);
});

test("a finished Iris is in the list with why it comes", async () => {
  plan = () => planOf([], { packs: [pack("Sun", { type: "ready" }, { kind: "shader" })], iris: { type: "comes", data: { project: "iris", version: "1.9", stage: "release", bytes: 1024 } } });
  await open();
  fireEvent.click(await screen.findByText("All 2 entries"));
  const [, iris] = within(screen.getByRole("table")).getAllByRole("row");
  expect([...iris!.children].map((cell) => cell.textContent)).toEqual(["Iris", "1.9", "1.0 KB", "Added for the shader packs"]);
});

test("the list of a plan has the packs and Iris too", async () => {
  const packs = [pack("Fancy"), pack("Old", { type: "forAnother", data: { game: "1.20.1" } })];
  plan = () => planOf([mod("Sodium")], { packs, iris: { type: "comes", data: { project: "iris", version: "1.9", stage: "beta", bytes: 3 * 1024 * 1024 } } });
  await open();
  fireEvent.click(await screen.findByText("All 4 entries"));
  const rows = within(screen.getByRole("table")).getAllByRole("row").map((row) => [...row.children].map((cell) => cell.textContent));
  expect(rows).toEqual([
    ["Name", "Build for 26.4.1", "Size", "Result"],
    ["Sodium", "1.0", "1.0 MB", "Ready"],
    ["Iris", "1.9", "3.0 MB", "Beta"],
    ["Fancy", "2.0", "2.0 MB", "Ready"],
    ["Old", "2.0", "2.0 MB", "For 1.20.1"],
  ]);
});
