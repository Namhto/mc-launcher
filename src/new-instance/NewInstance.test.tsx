import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { CoreError, FabricVersions, GameVersion, GameVersions, Kind, Memory, NewInstance as Wanted, PlannedMod, PlannedResult, PresetPlanSeen, PresetSeen } from "../core/bindings";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { iconsInTests } from "../parts/icons-in-tests";
import { NO_JAVA } from "../presets/java-in-tests";
import { lastApplied, setLastApplied } from "../presets/lastApplied";
import { addressOfNewWith, MODDED } from "../shell/route";
import { NewInstance } from "./NewInstance";

const version = (id: string, kind: Kind, released: string): GameVersion => ({
  id,
  kind,
  released: Date.parse(`${released}T12:00:00`) / 1000,
});
const versions = [
  version("26.4.1", "release", "2026-12-17"),
  version("26.4.1-rc-4", "snapshot", "2026-12-16"),
  version("1.21.8", "release", "2025-07-17"),
  version("1.8.9", "release", "2015-12-09"),
  version("b1.8.1", "old", "2011-09-19"),
];
const updated = Date.parse("2026-12-24T12:00:00") / 1000;
const list: GameVersions = { latest: "26.4.1", versions, updated, problem: null };
const offline: CoreError = { code: "network", message: "MC Launcher got no answer from Mojang." };

/** What the core answers each time it is asked, the last one again and again. */
let answers: (GameVersions | CoreError | Promise<GameVersions>)[];
const ofFabric: FabricVersions = {
  support: { type: "supported", data: { usual: "0.20.1", all: ["0.20.1", "0.19.3"].map((version) => ({ version, stable: true })) } },
  problem: null,
};
/** What the core answers for a version of the game, when it is not that Fabric supports it. */
let fabric: Record<string, FabricVersions | CoreError | Promise<FabricVersions>>;
/** What the core was asked to make, and what it answers in place of making it. */
let wanted: Wanted[];
let refusal: CoreError | undefined;

const preset = (id: string, mods: number, more: Partial<PresetSeen> = {}): PresetSeen => ({
  id,
  name: `Name of ${id}`,
  builds: "release",
  java: NO_JAVA,
  entries: Array.from({ length: mods }, (_, at) => ({ project: `${id}${at}`, kind: "mod", short: null })),
  fabric: mods > 0 ? "needed" : "nothing",
  brings: mods > 0,
  ...more,
});
let presets: PresetSeen[] | CoreError;
/** What a preset gives in a new instance, and for which version of the game and which preset it was asked for. */
let plan: (game: string) => PresetPlanSeen | CoreError | Promise<PresetPlanSeen>;
let planned: unknown[];
/** What it gives once the instance is made, and what was applied to it. */
let planOfTheNew: () => PresetPlanSeen | Promise<PresetPlanSeen>;
let applied: unknown[];
let notApplied: CoreError | undefined;
/** The presets, when the core takes its time to read them. */
let late: Promise<PresetSeen[]> | undefined;
/** What the core says when it is asked for the page of a mod. */
let notOpened: CoreError | undefined;
const planOf = (game: string, results: PlannedResult[]): PresetPlanSeen => {
  const mods = results.map((result, at): PlannedMod => ({ project: `p${at}`, name: `Mod ${at}`, kind: "mod", version: "1.0", bytes: 1024, result, isOptional: false }));
  const files = results.filter(({ type }) => ["ready", "unfinished", "added"].includes(type)).length;
  return { game, mods, removed: [], problems: [], torn: [], files, bytes: 1024 * files, changes: true, addsFabric: false, wakes: 0, token: "one", packs: [], sortsPacks: false, packsGoAbove: false, turnedOff: [], isPlain: results.every(({ type }) => type === "ready" || type === "added") };
};
const READY: PlannedResult = { type: "ready", data: { isAnother: false } };
const MISSING: PlannedResult = { type: "missing", data: { newestGame: null } };
const only = (stage: "beta" | "alpha"): PlannedResult => ({ type: "unfinished", data: { stage } });

function fail(answer: CoreError): never {
  // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
  throw answer;
}

const memory: Memory = {
  totalMb: 16384,
  spareMb: 12288,
  neededMb: 1024,
  leastMb: 512,
  mostMb: 16384,
  inherited: { value: 4096, origin: { type: "launcher" } },
};

beforeEach(() => {
  answers = [list];
  fabric = { "1.8.9": { support: { type: "notSupported" }, problem: null } };
  wanted = [];
  presets = [];
  plan = (game) => planOf(game, [READY]);
  planned = [];
  planOfTheNew = () => planOf("26.4.1", [READY]);
  applied = [];
  notApplied = undefined;
  late = undefined;
  setLastApplied(undefined);
  notOpened = undefined;
  refusal = undefined;
  window.history.replaceState(null, "", "#/new-instance");
  const icons = iconsInTests();
  mockIPC(async (command, args) => {
    if (command === "icons") return icons.answer(args);
    // The core has the folder "vanilla-1-8-9" already.
    if (command === "instance_folder") {
      const id = (args as { name: string }).name.toLowerCase().replaceAll(/[^a-z0-9]+/g, "-") || "instance";
      return id === "vanilla-1-8-9" ? `${id}-2` : id;
    }
    if (command === "create_instance") {
      wanted.push((args as { wanted: Wanted }).wanted);
      await Promise.resolve();
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (refusal) throw refusal;
      return { id: "made", ...wanted.at(-1) };
    }
    if (command === "memory") return memory;
    if (command === "presets") {
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if ("code" in presets) throw presets;
      return { all: (await late) ?? presets, unusable: [] };
    }
    // eslint-disable-next-line @typescript-eslint/only-throw-error
    if (command === "open_mod_page" && notOpened) throw notOpened;
    if (command === "plan_new_instance") {
      const of = args as { game: string; preset: string };
      planned.push([of.game, of.preset]);
      const answer = await plan(of.game);
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if ("code" in answer) throw answer;
      return answer;
    }
    if (command === "plan_preset") return planOfTheNew();
    if (command === "apply_preset") {
      if (notApplied) fail(notApplied);
      applied.push(args);
      return { type: "task", data: 7 };
    }
    if (command === "fabric_versions") {
      const answer = fabric[(args as { game: string }).game] ?? ofFabric;
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if ("code" in answer) throw answer;
      return answer;
    }
    if (command !== "game_versions") return null;
    const answer = answers.length > 1 ? answers.shift()! : answers[0]!;
    // Tauri fails with the plain answer, not with an `Error`.
    // eslint-disable-next-line @typescript-eslint/only-throw-error
    if ("code" in answer) throw answer;
    return answer;
  });
});

const open = () => render(<NewInstance heading={null} />);
const alerts = () => screen.getAllByRole("alert").map((alert) => alert.textContent).join("");
const tryAgain = () => screen.queryByRole("button", { name: /^(Try again|Show)/ });
const field = (name: string) => screen.getByRole<HTMLInputElement>("textbox", { name, hidden: true });
const type = (name: string, value: string) => fireEvent.change(field(name), { target: { value } });
const press = () => fireEvent.click(screen.getByRole("button", { name: "Create instance" }));
const latest = () => screen.findByRole<HTMLInputElement>("radio", { name: /^Latest release/ });
const another = () => screen.getByRole<HTMLInputElement>("radio", { name: /^Another version/ });
const all = () => screen.queryByRole("radiogroup", { name: "Versions" });
const rows = () => (all() ? within(all()!).getAllByRole<HTMLInputElement>("radio") : []);
const ids = () => rows().map((row) => row.parentElement!.querySelector(".version-id")!.textContent);
const search = (typed: string) => fireEvent.change(screen.getByRole("searchbox", { name: "Search" }), { target: { value: typed } });
const show = (kind: string) => choose(screen.getByRole("combobox", { name: "Show" }), kind);

test("the latest release is chosen, and the list opens only for another version", async () => {
  open();

  expect((await latest()).checked).toBe(true);
  expect((await latest()).parentElement!.parentElement!.textContent).toBe("Latest release 26.4.1 · 17 Dec 2026");
  expect(another().checked).toBe(false);
  expect(all()).toBeNull();
  expect(screen.queryByRole("searchbox")).toBeNull();

  fireEvent.click(another());

  // Something is chosen at any moment.
  expect(ids()).toEqual(["26.4.1", "1.21.8", "1.8.9"]);
  expect(rows().map((row) => row.checked)).toEqual([true, false, false]);
  fireEvent.click(rows()[2]!);
  expect(rows()[2]!.checked).toBe(true);
  expect(another().parentElement!.parentElement!.textContent).toBe("Another version 1.8.9 · 9 Dec 2015");

  fireEvent.click(await latest());
  expect(all()).toBeNull();
  fireEvent.click(another());
  expect(rows()[0]!.checked).toBe(true);
});

test("the list is filtered by the sort of version and by what is typed", async () => {
  open();
  await latest();
  fireEvent.click(another());
  screen.getByText("3 versions found");

  show("Snapshots");
  expect(ids()).toEqual(["26.4.1-rc-4"]);
  screen.getByText("1 version found");
  show("Old versions");
  expect(ids()).toEqual(["b1.8.1"]);
  show("All versions");
  expect(ids()).toEqual(versions.map(({ id }) => id));
  expect(rows().map((row) => row.parentElement!.querySelector(".version-kind")?.textContent)).toEqual([
    undefined,
    "Snapshot",
    undefined,
    undefined,
    "Old version",
  ]);

  search("1.8");
  expect(ids()).toEqual(["1.8.9", "b1.8.1"]);
  show("Releases");
  expect(ids()).toEqual(["1.8.9"]);
});

test("the search for a version is a part of its own, below the choice", async () => {
  open();
  await latest();
  expect(screen.queryByRole("group", { name: "Find a version" })).toBeNull();
  fireEvent.click(another());
  const part = within(screen.getByRole("group", { name: "Find a version" }));
  part.getByRole("searchbox", { name: "Search" });
  part.getByRole("radiogroup", { name: "Versions" });
  expect(part.queryByRole("radio", { name: /^Latest release/ })).toBeNull();
});

test("the only version that a search finds is chosen", async () => {
  open();
  await latest();
  fireEvent.click(another());
  const chosen = () => another().parentElement!.parentElement!.textContent;

  search("1");
  expect(ids().length).toBeGreaterThan(1);
  expect(chosen()).toBe("Another version Older releases and snapshots");

  search("1.8.9");
  expect(rows().map((row) => row.checked)).toEqual([true]);
  expect(chosen()).toBe("Another version 1.8.9 · 9 Dec 2015");
  screen.getByText("1 version found, and it is chosen");

  // It stays chosen, as after a press on it.
  search("");
  expect(chosen()).toBe("Another version 1.8.9 · 9 Dec 2015");
  screen.getByText("3 versions found");

  // The filter alone chooses nothing, and with a search it does.
  show("Old versions");
  screen.getByText("1 version found");
  expect(chosen()).toBe("Another version 1.8.9 · 9 Dec 2015");
  show("Releases");
  search("b1");
  screen.getByText("0 versions found");
  show("Old versions");
  expect(chosen()).toContain("b1.8.1");

  show("Releases");
  search("rc");
  fireEvent.click(screen.getByRole("button", { name: "Show 1 of another kind" }));
  expect(chosen()).toContain("26.4.1-rc-4");
});

test("a search that finds nothing says where there is more", async () => {
  open();
  await latest();
  fireEvent.click(another());

  search("rc");
  expect(all()).toBeNull();
  screen.getByText("0 versions found");
  fireEvent.click(screen.getByRole("button", { name: "Show 1 of another kind" }));

  expect(ids()).toEqual(["26.4.1-rc-4"]);
  expect(document.activeElement).toBe(screen.getByRole("searchbox"));

  // Without a match of any kind the way back is to clear the search.
  search("nothing");
  screen.getByText("0 versions found");
  expect(tryAgain()).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Clear the search" }));
  expect(screen.getByRole<HTMLInputElement>("searchbox").value).toBe("");
  expect(document.activeElement).toBe(screen.getByRole("searchbox"));
  expect(ids().length).toBeGreaterThan(1);
  expect(screen.queryByRole("button", { name: "Clear the search" })).toBeNull();
});

test("without a network the list from before says how old it is, until Mojang answers", async () => {
  answers = [{ ...list, problem: offline }, { ...list, problem: offline }, list];
  open();

  expect((await latest()).checked).toBe(true);
  const old = `${offline.message} This list was last updated on 24 Dec 2026.`;
  const line = screen.getByText(old);
  // The player can go on, so it is no problem.
  expect(alerts()).toBe("");
  fireEvent.click(another());
  fireEvent.click(rows()[1]!);

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(line.textContent).toBe("Asking Mojang which versions there are.");
  expect(document.activeElement).toBe(line);
  await waitFor(() => expect(line.textContent).toBe(old));

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(line.textContent).toBe("The list of versions is up to date."));
  expect(tryAgain()).toBeNull();
  // What was chosen stays.
  expect(rows()[1]!.checked).toBe(true);
});

test("the latest release stays the choice when a newer list names another one", async () => {
  const newer = version("26.5", "release", "2027-01-10");
  answers = [{ ...list, problem: offline }, { ...list, latest: "26.5", versions: [newer, ...versions] }];
  open();
  await latest();
  fireEvent.click(another());
  fireEvent.click(rows()[1]!);
  fireEvent.click(await latest());

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await screen.findByText("The list of versions is up to date.");

  expect((await latest()).checked).toBe(true);
  expect((await latest()).parentElement!.parentElement!.textContent).toBe("Latest release 26.5 · 10 Jan 2027");
  expect(another().parentElement!.parentElement!.textContent).toMatch(/^Another version Older releases/);
  fireEvent.click(another());
  expect(ids()[rows().findIndex((row) => row.checked)]).toBe("26.5");
});

test("without any list the screen says why, and asks again", async () => {
  let answer: (list: GameVersions) => void;
  answers = [offline, new Promise((done) => (answer = done))];
  open();
  screen.getByText("Asking Mojang which versions there are.");

  await waitFor(() => expect(alerts()).toBe(offline.message));
  expect(screen.queryByRole("radio")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(alerts()).toBe("");
  expect(tryAgain()).toBeNull();

  answer!(list);
  expect((await latest()).checked).toBe(true);
});

test("everything is filled in, and the instance is made with one press", async () => {
  open();
  await latest();

  screen.getByText("Everything is filled in already. Change what you like, then create it.");
  expect(screen.getByRole<HTMLInputElement>("radio", { name: /^Vanilla/ }).checked).toBe(true);
  expect(field("Name").value).toBe("Vanilla 26.4.1");
  await waitFor(() => expect(field("Folder name").value).toBe("vanilla-26-4-1"));
  const more = field("Folder name").closest("details")!;
  expect(more.open).toBe(false);
  expect(more.textContent).not.toContain("Changed");
  screen.getByText("Will download Minecraft 26.4.1 and the Java it needs.");

  press();
  // The second press of a double click.
  press();

  await waitFor(() => expect(window.location.hash).toBe("#/instances/made"));
  expect(wanted).toEqual([
    { name: "Vanilla 26.4.1", game: { version: "26.4.1", type: "release" }, loader: null, folder: null, memoryMb: null },
  ]);
});

test("the name and the folder follow the version until the player types their own", async () => {
  open();
  await latest();
  fireEvent.click(another());
  show("All versions");
  fireEvent.click(rows()[3]!);

  expect(field("Name").value).toBe("Vanilla 1.8.9");
  await waitFor(() => expect(field("Folder name").value).toBe("vanilla-1-8-9-2"));
  screen.getByText("Will download Minecraft 1.8.9 and the Java it needs.");

  type("Name", "PvP");
  await waitFor(() => expect(field("Folder name").value).toBe("pvp"));
  type("Folder name", "my-pvp");
  screen.getByText("Changed");
  fireEvent.click(rows()[1]!);
  expect(field("Name").value).toBe("PvP");
  expect(field("Folder name").value).toBe("my-pvp");
  fireEvent.submit(field("Name").form!);

  await waitFor(() => expect(window.location.hash).toBe("#/instances/made"));
  expect(wanted).toEqual([{ name: "PvP", game: { version: "26.4.1-rc-4", type: "snapshot" }, loader: null, folder: "my-pvp", memoryMb: null }]);
});

test("a folder name that is left empty is the usual one again", async () => {
  open();
  await latest();
  type("Folder name", "");
  expect(field("Folder name").value).toBe("");
  fireEvent.blur(field("Folder name"));

  await waitFor(() => expect(field("Folder name").value).toBe("vanilla-26-4-1"));
  type("Folder name", "");
  press();
  await waitFor(() => expect(wanted).toHaveLength(1));
  expect(wanted[0]!.folder).toBeNull();
});

test("the usual folder name is no wish of the player, also when they typed it", async () => {
  open();
  await latest();
  type("Name", "Survival");
  await waitFor(() => expect(field("Folder name").value).toBe("survival"));
  type("Folder name", "surviva");
  screen.getByText("Changed");
  type("Folder name", "survival");
  expect(screen.queryByText("Changed")).toBeNull();
  press();

  await waitFor(() => expect(wanted).toHaveLength(1));
  expect(wanted[0]!.folder).toBeNull();
});

test("what the core refuses is said, and the player can go on", async () => {
  refusal = { code: "invalidInput", message: "Give the instance a name." };
  open();
  await latest();
  type("Name", "");
  expect(field("Name").value).toBe("");
  const scrolled = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  press();

  await waitFor(() => expect(alerts()).toBe(refusal!.message));
  // The button can be far below what it says.
  expect(scrolled).toHaveBeenCalledOnce();
  expect((scrolled.mock.contexts[0] as HTMLElement).textContent).toBe(refusal.message);
  expect(window.location.hash).toBe("#/new-instance");

  refusal = undefined;
  type("Name", "Mine");
  expect(alerts()).toBe("");
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/instances/made"));
  expect(wanted.map(({ name }) => name)).toEqual(["", "Mine"]);
});

test("a version that a newer list does not have is not created", async () => {
  const newer = { ...list, versions: versions.filter(({ id }) => id !== "1.8.9") };
  answers = [{ ...list, problem: offline }, newer];
  open();
  await latest();
  fireEvent.click(another());
  fireEvent.click(rows()[2]!);
  expect(field("Name").value).toBe("Vanilla 1.8.9");

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await screen.findByText("The list of versions is up to date.");

  expect(rows()[0]!.checked).toBe(true);
  expect(field("Name").value).toBe("Vanilla 26.4.1");
  press();
  await waitFor(() => expect(wanted).toHaveLength(1));
  expect(wanted[0]!.game).toEqual({ version: "26.4.1", type: "release" });
});

test("whoever leaves while the instance is made stays where they went", async () => {
  const { unmount } = open();
  await latest();
  press();
  window.history.replaceState(null, "", "#/settings");
  unmount();

  await waitFor(() => expect(wanted).toHaveLength(1));
  await new Promise((done) => setTimeout(done, 20));
  expect(window.location.hash).toBe("#/settings");
});

test("the memory is under More options, and only a value of its own goes with the instance", async () => {
  open();
  await latest();
  const options = () => document.querySelector("details")!;
  const slider = await screen.findByRole<HTMLInputElement>("slider", { name: "Memory for the game", hidden: true });
  expect(options().contains(slider)).toBe(true);
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  const move = (to: number) => {
    fireEvent.input(slider, { target: { value: String(to) } });
    fireEvent.change(slider);
  };

  const untouched = /^The usual amount, until you move it\. This computer has/;
  screen.getByText(untouched);
  move(6144);
  expect(screen.queryByText(untouched)).toBeNull();
  expect(options().textContent).toContain("Changed");
  move(4096);
  expect(options().textContent).not.toContain("Changed");
  move(6144);
  press();

  await waitFor(() => expect(wanted).toMatchObject([{ name: "Vanilla 26.4.1", memoryMb: 6144 }]));
});

const vanilla = () => screen.getByRole<HTMLInputElement>("radio", { name: /^Vanilla/ });
const createButton = () => screen.getByRole("button", { name: "Create instance" });
const modded = () => screen.getByRole<HTMLInputElement>("radio", { name: /^Modded/ });
const aboutModded = () => modded().closest("label")!.textContent;
const pick = (id: string) => fireEvent.click(rows()[ids().indexOf(id)]!);

test("with Modded the instance gets Fabric, and the name says so", async () => {
  let resolve: (found: FabricVersions) => void;
  fabric["26.4.1"] = new Promise((done) => (resolve = done));
  open();
  await latest();
  expect(vanilla().checked).toBe(true);
  expect(aboutModded()).toBe("Modded Adds Fabric, which loads mods");
  // It can be chosen before Fabric has answered, and nothing is made until then.
  fireEvent.click(modded());
  expect(aboutModded()).toBe("Modded Asking Fabric about 26.4.1.");
  expect(createButton().getAttribute("aria-disabled")).toBe("true");
  press();
  resolve!(ofFabric);
  await screen.findByText("Adds Fabric, which loads mods");
  expect(wanted).toEqual([]);

  expect(modded().checked).toBe(true);
  expect(field("Name").value).toBe("Fabric 26.4.1");
  await waitFor(() => expect(field("Folder name").value).toBe("fabric-26-4-1"));
  screen.getByText("Will download Minecraft 26.4.1, Fabric and the Java it needs.");
  press();

  await waitFor(() => expect(wanted).toHaveLength(1));
  expect(wanted[0]).toEqual({
    name: "Fabric 26.4.1",
    game: { version: "26.4.1", type: "release" },
    loader: { kind: "fabric", version: "0.20.1" },
    folder: null,
    memoryMb: null,
  });
});

test("with Modded another version of Fabric can be chosen under More options", async () => {
  open();
  await latest();
  const options = () => document.querySelector("details")!.textContent;
  const loader = () => screen.queryByRole("combobox", { name: "Fabric Loader", hidden: true });
  expect(loader()).toBeNull();
  expect(options()).toContain("Memory and the name of the folder");
  fireEvent.click(modded());
  await waitFor(() => expect(loader()).toBeTruthy());
  expect(options()).toContain("The Fabric version, the memory and the name of the folder");
  expect(loader()!.textContent).toBe("0.20.1, recommended");

  expect(options()).not.toContain("Changed");
  choose(loader()!, "0.19.3");
  expect(options()).toContain("Changed");
  // It is of no meaning without Fabric.
  fireEvent.click(vanilla());
  expect(options()).not.toContain("Changed");
  fireEvent.click(modded());
  press();

  await waitFor(() => expect(wanted).toHaveLength(1));
  expect(wanted[0]!.loader).toEqual({ kind: "fabric", version: "0.19.3" });
});

test("a version that Fabric does not support can be Vanilla only, until another one is chosen", async () => {
  open();
  await latest();
  fireEvent.click(modded());
  fireEvent.click(another());
  pick("1.8.9");

  await screen.findByText("Fabric does not support 1.8.9.");
  expect(modded().getAttribute("aria-disabled")).toBe("true");
  // It keeps the keyboard, but cannot be chosen.
  modded().focus();
  fireEvent.click(modded());
  expect(document.activeElement).toBe(modded());
  expect(modded().checked).toBe(false);
  expect(vanilla().checked).toBe(true);
  expect(field("Name").value).toBe("Vanilla 1.8.9");
  expect(tryAgain()).toBeNull();
  press();
  await waitFor(() => expect(wanted).toHaveLength(1));
  expect(wanted[0]!.loader).toBeNull();
  cleanup();

  open();
  await latest();
  fireEvent.click(modded());
  fireEvent.click(another());
  pick("1.8.9");
  await screen.findByText("Fabric does not support 1.8.9.");
  pick("1.21.8");
  await waitFor(() => expect(field("Name").value).toBe("Fabric 1.21.8"));
  expect(modded().checked).toBe(true);
});

test("who presses Modded where there is none has not chosen it for another version", async () => {
  open();
  await latest();
  fireEvent.click(another());
  pick("1.8.9");
  await screen.findByText("Fabric does not support 1.8.9.");
  fireEvent.click(modded());
  pick("1.21.8");

  await waitFor(() => expect(modded().getAttribute("aria-disabled")).toBe("false"));
  expect(vanilla().checked).toBe(true);
  expect(field("Name").value).toBe("Vanilla 1.21.8");
});

test("without an answer of Fabric the screen says why, and asks again", async () => {
  const away: CoreError = { code: "network", message: "MC Launcher got no answer from Fabric." };
  const old: FabricVersions = { support: { type: "notSupported" }, problem: away };
  for (const answer of [away, old]) {
    let resolve: (found: FabricVersions) => void;
    fabric["26.4.1"] = answer;
    window.history.replaceState(null, "", MODDED);
    open();

    const line = await screen.findByText(away.message);
    expect(aboutModded()).toBe("Modded Without Fabric's answer only Vanilla can be chosen.");
    expect(modded().getAttribute("aria-disabled")).toBe("true");
    expect(vanilla().checked).toBe(true);

    fabric["26.4.1"] = new Promise((done) => (resolve = done));
    fireEvent.click(tryAgain()!);
    expect(document.activeElement).toBe(line);
    expect(line.textContent).toBe("Asking Fabric about 26.4.1.");
    // Nothing says meanwhile that it can be chosen.
    expect(aboutModded()).toBe("Modded Without Fabric's answer only Vanilla can be chosen.");
    resolve!(ofFabric);
    // What the player wanted is the choice again.
    await waitFor(() => expect(field("Name").value).toBe("Fabric 26.4.1"));
    await screen.findByText("Adds Fabric, which loads mods");
    expect(line.textContent).toBe("Fabric has answered.");
    expect(tryAgain()).toBeNull();
    cleanup();
  }
});

test("an answer that comes late does not count for the version chosen since", async () => {
  let resolve: (found: FabricVersions) => void;
  fabric["26.4.1"] = new Promise((done) => (resolve = done));
  open();
  await latest();
  fireEvent.click(modded());
  fireEvent.click(another());
  pick("1.21.8");
  await waitFor(() => expect(createButton().getAttribute("aria-disabled")).toBe("false"));

  await act(async () => resolve!(await Promise.resolve({ support: { type: "notSupported" }, problem: null })));

  expect(aboutModded()).toBe("Modded Adds Fabric, which loads mods");
  expect(field("Name").value).toBe("Fabric 1.21.8");
  expect(createButton().getAttribute("aria-disabled")).toBe("false");
});

test("without a network one button asks Mojang and Fabric again", async () => {
  const away: CoreError = { code: "network", message: "MC Launcher got no answer from Fabric." };
  answers = [{ ...list, problem: offline }, list];
  fabric["26.4.1"] = away;
  open();
  await latest();
  await screen.findByText(away.message);
  expect(screen.getAllByRole("button", { name: "Try again" })).toHaveLength(1);

  delete fabric["26.4.1"];
  fireEvent.click(tryAgain()!);
  await screen.findByText("Adds Fabric, which loads mods");
  await waitFor(() => expect(screen.queryByText(away.message)).toBeNull());
  expect(tryAgain()).toBeNull();
});

test("with the lists of before the instance can still be made", async () => {
  fabric["26.4.1"] = { ...ofFabric, problem: { code: "network", message: "MC Launcher got no answer from Fabric." } };
  open();
  await latest();
  fireEvent.click(modded());

  await screen.findByText("Adds Fabric, which loads mods");
  expect(modded().checked).toBe(true);
  expect(tryAgain()).toBeNull();
});

test("the way to play with mods has chosen them already", async () => {
  window.history.replaceState(null, "", MODDED);
  open();
  await latest();

  expect(modded().checked).toBe(true);
  await waitFor(() => expect(createButton().getAttribute("aria-disabled")).toBe("false"));
  expect(field("Name").value).toBe("Fabric 26.4.1");
});

const presetBox = () => screen.queryByRole("combobox", { name: "Preset to start from" });
const openModded = async (address = MODDED) => {
  window.history.replaceState(null, "", address);
  render(<NewInstance preset={address === MODDED ? undefined : "mine"} heading={null} />);
  await latest();
  await waitFor(() => expect(createButton().getAttribute("aria-disabled")).toBe("false"));
};

test("a preset can be chosen for an instance with mods, and says what it gives for the version", async () => {
  presets = [preset("mine", 7), preset("empty", 0), preset("packs", 1, { entries: [{ project: "a", kind: "mod", short: null }, { project: "b", kind: "datapack", short: null }] })];
  plan = (game) => planOf(game, game === "1.21.8" ? [READY] : [READY, READY, only("beta"), only("alpha"), MISSING, { type: "gone" }, { type: "notAMod" }, { type: "added", data: { neededBy: "Mod 1", isThere: false } }]);
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  expect(presetBox()!.textContent).toBe("No preset");
  expect(entriesOf(presetBox()!)).toEqual(["No preset", "Name of mine, 7 mods", "Name of empty, Nothing in it yet", "Name of packs, 1 mod, 1 data pack"]);
  expect(planned).toEqual([]);

  choose(presetBox()!, "Name of mine, 7 mods");
  await screen.findByText("For 26.4.1: 2 are ready, 1 is a beta, 1 is an alpha, 1 is not there yet, 1 is not on Modrinth any more, 1 data pack is left out. After Create you see all of it before it is installed.");
  screen.getByText("Will download Minecraft 26.4.1, Fabric, the Java it needs and 5 mods.");
  // Each mod is one step deeper.
  expect(screen.getByText("All 8 entries").closest("details")!.open).toBe(false);

  fireEvent.click(another());
  pick("1.21.8");
  await screen.findByText("For 1.21.8: 1 is ready.");
  expect(planned).toEqual([["26.4.1", "mine"], ["1.21.8", "mine"]]);
  screen.getByText("Will download Minecraft 1.21.8, Fabric, the Java it needs and 1 mod.");

  // Vanilla has no mods, and takes the preset away.
  fireEvent.click(vanilla());
  expect(presetBox()!.textContent).toBe("No preset");
  screen.getByText("Will download Minecraft 1.21.8 and the Java it needs.");
  fireEvent.click(modded());
  expect(presetBox()!.textContent).toBe("No preset");

  choose(presetBox()!, "Name of mine, 7 mods");
  choose(presetBox()!, "Name of empty, Nothing in it yet");
  screen.getByText("Will download Minecraft 1.21.8, Fabric and the Java it needs.");
  await waitFor(() => expect(planned.length).toBeGreaterThan(2));
  expect(planned).not.toContainEqual(["1.21.8", "empty"]);
});

test("with a preset that leaves something to decide, the review of its mods comes after Create", async () => {
  presets = [preset("mine", 2), preset("empty", 0)];
  plan = (game) => planOf(game, [READY, only("beta")]);
  await openModded(addressOfNewWith("mine"));
  await waitFor(() => expect(presetBox()!.textContent).toBe("Name of mine, 2 mods"));
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/apply-to-instance/made/mine"));
  expect(wanted).toHaveLength(1);
  expect(applied).toEqual([]);
  cleanup();

  // One without mods has nothing to review, and an instance for mods has none yet.
  for (const other of ["Name of empty, Nothing in it yet", "No preset"]) {
    await openModded(addressOfNewWith("mine"));
    await waitFor(() => expect(presetBox()).not.toBeNull());
    choose(presetBox()!, other);
    press();
    await waitFor(() => expect(window.location.hash).toBe("#/add-mods/made"));
    cleanup();
  }
});

test("with nothing left to decide the mods of the preset come with Create", async () => {
  presets = [preset("mine", 2)];
  await openModded(addressOfNewWith("mine"));
  await screen.findByText("For 26.4.1: 1 is ready.");
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/instance/made/mods"));
  expect(applied).toEqual([{ instance: "made", preset: "mine", skipped: [], token: "one" }]);
  // The tab says how it went.
  expect(lastApplied()).toEqual({ task: 7, instance: "made", preset: "mine" });
});

test("packs alone come with Create too", async () => {
  presets = [preset("mine", 0, { entries: [{ project: "b", kind: "resourcepack", short: null }], brings: true })];
  planOfTheNew = () => ({ ...planOf("26.4.1", []), isPlain: true });
  await openModded(addressOfNewWith("mine"));
  await waitFor(() => expect(presetBox()!.textContent).toContain("Name of mine"));
  press();
  await waitFor(() => expect(applied).toEqual([{ instance: "made", preset: "mine", skipped: [], token: "one" }]));
});

test("shader packs name Iris and Fabric before Create", async () => {
  presets = [preset("mine", 0, { entries: [{ project: "sun", kind: "shaderpack", short: null }], fabric: "used", brings: true })];
  const sun: PresetPlanSeen["packs"][number] = { project: "sun", name: "Sun", kind: "shader", version: "1", bytes: 1024, result: { type: "ready" }, isOptional: false };
  plan = (game) => ({ ...planOf(game, []), packs: [sun], files: 3, iris: { type: "comes", data: { project: "iris", version: "1.9", stage: "release", bytes: 1024 } }, isPlain: false });
  await openModded(addressOfNewWith("mine"));
  await screen.findByText("For 26.4.1: 1 pack is ready, Iris comes with the shader packs. After Create you see all of it before it is installed.");
  screen.getByText("Will download Minecraft 26.4.1 and the Java it needs. Then Fabric and 3 files for the preset.");
});

/** They come without Fabric too, and only Iris is missing then. */
test("shader packs alone can be chosen without Fabric, and do not choose Modded", async () => {
  presets = [preset("sun", 0, { entries: [{ project: "sun", kind: "shaderpack", short: null }], fabric: "used", brings: true })];
  open();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  choose(presetBox()!, "Name of sun, 1 shader pack");
  expect(vanilla().checked).toBe(true);

  fireEvent.click(another());
  pick("1.8.9");
  await screen.findByText(/Fabric does not support 1\.8\.9/);
  expect(presetBox()!.textContent).toBe("Name of sun, 1 shader pack");
  entriesOf(presetBox()!);
  expect(screen.getByRole("option", { name: /^Name of sun/ }).getAttribute("aria-disabled")).not.toBe("true");
});

test("what the core does not call plain is seen before it comes", async () => {
  presets = [preset("mine", 1)];
  planOfTheNew = () => ({ ...planOf("26.4.1", [READY]), isPlain: false });
  await openModded(addressOfNewWith("mine"));
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/apply-to-instance/made/mine"));
  expect(applied).toEqual([]);
});

test("what cannot begin at once is seen in its plan", async () => {
  presets = [preset("mine", 1)];
  refusal = undefined;
  notApplied = { code: "invalidInput", message: "Something has changed." };
  await openModded(addressOfNewWith("mine"));
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/apply-to-instance/made/mine"));
  expect(lastApplied()).toBeUndefined();
});

test("Create waits until the preset that the player came with is known", async () => {
  let answer: (presets: PresetSeen[]) => void = () => {};
  late = new Promise((done) => (answer = done));
  window.history.replaceState(null, "", addressOfNewWith("mine"));
  render(<NewInstance preset="mine" heading={null} />);
  await latest();
  await act(() => new Promise((done) => setTimeout(done, 5)));
  expect(createButton().getAttribute("aria-disabled")).toBe("true");
  press();
  expect(wanted).toEqual([]);
  act(() => answer([preset("mine", 1)]));
  await waitFor(() => expect(createButton().getAttribute("aria-disabled")).toBe("false"));
  expect(modded().checked).toBe(true);
});

test("who chose the preset for an instance goes back to that choice", async () => {
  presets = [preset("mine", 1)];
  render(<NewInstance preset="mine" from="plain" heading={null} />);
  await latest();
  for (const name of ["Apply a preset", "Cancel"]) expect(screen.getByRole("link", { name }).getAttribute("href")).toBe("#/apply-to-instance/plain/mine/chosen");
});

test("the mods come also when the player has left meanwhile, and nobody is taken away", async () => {
  presets = [preset("mine", 1)];
  let answer: (plan: PresetPlanSeen) => void = () => {};
  planOfTheNew = () => new Promise((done) => (answer = done));
  await openModded(addressOfNewWith("mine"));
  press();
  await waitFor(() => expect(wanted).toHaveLength(1));
  await act(() => new Promise((done) => setTimeout(done, 5)));
  cleanup();
  window.location.hash = "#/settings";
  answer(planOf("26.4.1", [READY]));
  await waitFor(() => expect(applied).toHaveLength(1));
  expect(window.location.hash).toBe("#/settings");
});

test("the presets can be chosen at once, and one with mods brings Modded along", async () => {
  presets = [preset("mine", 2), preset("heavy", 0, { java: { ...NO_JAVA, memoryMb: 6144 }, brings: true })];
  open();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  expect(vanilla().checked).toBe(true);
  screen.getByText("Brings its mods, packs and settings along, and Fabric when it needs it.");
  choose(presetBox()!, "Name of heavy, Java settings only");
  expect(vanilla().checked).toBe(true);
  choose(presetBox()!, "Name of mine, 2 mods");
  expect(modded().checked).toBe(true);
  choose(presetBox()!, "Name of heavy, Java settings only");
  expect(modded().checked).toBe(true);
  // This one needs no mods.
  fireEvent.click(vanilla());
  expect(presetBox()!.textContent).toBe("Name of heavy, Java settings only");
});

test("without Fabric a preset with mods cannot be chosen, and is there again with a version that has it", async () => {
  presets = [preset("mine", 2), preset("heavy", 0, { java: { ...NO_JAVA, memoryMb: 6144 }, brings: true })];
  await openModded(addressOfNewWith("mine"));
  fireEvent.click(another());
  pick("1.8.9");
  await screen.findByText("Fabric does not support 1.8.9. A preset with mods needs it.");
  expect(vanilla().checked).toBe(true);
  expect(presetBox()!.textContent).toBe("No preset");
  entriesOf(presetBox()!);
  const [, mine, heavy] = screen.getAllByRole("option");
  expect(mine!.getAttribute("aria-disabled")).toBe("true");
  expect(mine!.textContent).toContain("Fabric does not support 1.8.9.");
  expect(heavy!.getAttribute("aria-disabled")).not.toBe("true");
  fireEvent.click(mine!);
  expect(presetBox()!.textContent).toBe("No preset");

  pick("1.21.8");
  await waitFor(() => expect(presetBox()!.textContent).toBe("Name of mine, 2 mods"));
  expect(modded().checked).toBe(true);
});

test("who comes from a preset goes back to it", async () => {
  presets = [preset("mine", 2)];
  await openModded(addressOfNewWith("mine"));
  await waitFor(() => expect(presetBox()).not.toBeNull());
  for (const name of ["Name of mine", "Cancel"]) expect(screen.getByRole("link", { name }).getAttribute("href")).toBe("#/preset/mine");
  cleanup();
  await openModded();
  for (const name of ["Instances", "Cancel"]) expect(screen.getByRole("link", { name }).getAttribute("href")).toBe("#/instances");
});

test("a preset for Vanilla does nothing", async () => {
  presets = [preset("mine", 2)];
  await openModded(addressOfNewWith("mine"));
  await waitFor(() => expect(presetBox()).not.toBeNull());
  fireEvent.click(vanilla());
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/instances/made"));
});

test("without presets there is no choice, and without an answer the screen says why", async () => {
  await openModded();
  expect(presetBox()).toBeNull();
  cleanup();

  presets = { code: "storage", message: "The presets cannot be read." };
  await openModded();
  await waitFor(() => expect(alerts()).toBe("The presets cannot be read."));
  expect(presetBox()).toBeNull();
  cleanup();

  presets = [preset("mine", 2)];
  plan = () => ({ code: "network", message: "There is no network." });
  await openModded(addressOfNewWith("mine"));
  await screen.findByText("There is no network.");
  planOfTheNew = () => fail({ code: "network", message: "There is no network." });
  // The instance can be made all the same.
  expect(createButton().getAttribute("aria-disabled")).toBe("false");
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/apply-to-instance/made/mine"));
  cleanup();
  await openModded(addressOfNewWith("mine"));
  const again = await screen.findByText("There is no network.");
  plan = (game) => planOf(game, [READY, READY]);
  fireEvent.click(tryAgain()!);
  expect(document.activeElement).toBe(again);
  await waitFor(() => expect(again.textContent).toBe("For 26.4.1: 2 are ready."));
  expect(tryAgain()).toBeNull();
});

test("what was refused is over once another preset or another loader is chosen", async () => {
  presets = [preset("mine", 1)];
  refusal = { code: "invalidInput", message: "Give the instance a name." };
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  for (const change of [
    () => choose(presetBox()!, "Name of mine, 1 mod"),
    () => choose(screen.getByRole("combobox", { name: "Fabric Loader", hidden: true }), "0.19.3"),
  ]) {
    press();
    await waitFor(() => expect(alerts()).toBe(refusal!.message));
    change();
    expect(alerts()).toBe("");
  }
});

test("Create does not wait for what the preset gives", async () => {
  presets = [preset("mine", 2)];
  plan = () => new Promise(() => {});
  await openModded(addressOfNewWith("mine"));
  await screen.findByText("Looking at what the preset gives");
  press();
  await waitFor(() => expect(wanted).toHaveLength(1));
  await waitFor(() => expect(window.location.hash).toBe("#/instance/made/mods"));
});

test("without a mod in the preset there is nothing to confirm", async () => {
  presets = [preset("packs", 0, { entries: [{ project: "b", kind: "datapack", short: null }] })];
  plan = (game) => planOf(game, [{ type: "notAMod" }]);
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  choose(presetBox()!, "Name of packs, 1 data pack");
  await screen.findByText("For 26.4.1: 1 data pack is left out.");
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/add-mods/made"));
});

test("a preset with Java settings alone comes with Create as well", async () => {
  presets = [preset("heavy", 0, { java: { ...NO_JAVA, memoryMb: 6144 }, brings: true })];
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  choose(presetBox()!, "Name of heavy, Java settings only");
  await screen.findByText("It has only Java settings.");
  press();
  await waitFor(() => expect(window.location.hash).toBe("#/instance/made/settings"));
  expect(applied).toHaveLength(1);
});

test("Java settings beside the mods are named as well", async () => {
  presets = [preset("packs", 0, { entries: [{ project: "b", kind: "datapack", short: null }], java: { ...NO_JAVA, gc: "g1" }, brings: true })];
  plan = (game) => planOf(game, [{ type: "notAMod" }]);
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  choose(presetBox()!, "Name of packs, 1 data pack");
  await screen.findByText("For 26.4.1: 1 data pack is left out. It also has Java settings. After Create you see all of it before it is installed.");
});

test("the memory of the preset holds until the player moves the slider, also to the usual amount", async () => {
  presets = [preset("heavy", 0, { java: { ...NO_JAVA, memoryMb: 6144 }, brings: true })];
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  const slider = await screen.findByRole<HTMLInputElement>("slider", { name: "Memory for the game", hidden: true });
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  choose(presetBox()!, "Name of heavy, Java settings only");
  expect(slider.getAttribute("aria-valuetext")).toBe("6 GB");
  screen.getByText(/^As the preset has it, until you move it\. This computer has/);

  fireEvent.input(slider, { target: { value: "4096" } });
  fireEvent.change(slider);
  press();
  await waitFor(() => expect(wanted).toMatchObject([{ memoryMb: 4096 }]));
});

test("no preset comes first, whatever the others are called", async () => {
  presets = [preset("zebra", 1), preset("2026", 2)];
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  expect(entriesOf(presetBox()!)).toEqual(["No preset", "Name of zebra, 1 mod", "Name of 2026, 2 mods"]);
});

test("what comes of the choice is brought into view", async () => {
  presets = [preset("mine", 2)];
  await openModded();
  await waitFor(() => expect(presetBox()).not.toBeNull());
  const scrolled = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  const inView = () => scrolled.mock.contexts.map((part) => (part as HTMLElement).textContent).filter((text) => text.startsWith("For") || text.startsWith("Looking"));
  choose(presetBox()!, "Name of mine, 2 mods");
  expect(inView()).toHaveLength(1);
  await screen.findByText(/^For 26.4.1/);
  expect(inView()).toHaveLength(2);

  // Another version is not such a choice: the player is further up.
  fireEvent.click(another());
  pick("1.21.8");
  await screen.findByText(/^For 1.21.8/);
  expect(inView()).toHaveLength(2);
});

test("while another version is looked at, nothing is said about the one before", async () => {
  presets = [preset("mine", 2)];
  await openModded(addressOfNewWith("mine"));
  await screen.findByText(/^For 26.4.1/);
  plan = () => new Promise(() => {});
  fireEvent.click(another());
  pick("1.21.8");
  await screen.findByText("Looking at what the preset gives");
  expect(screen.queryByText("1 entry")).toBeNull();
  screen.getByText("Will download Minecraft 1.21.8, Fabric and the Java it needs.");
});

test("a page that cannot be opened is said until another preset is chosen", async () => {
  presets = [preset("mine", 1), preset("other", 1)];
  notOpened = { code: "storage", message: "Your browser could not be opened." };
  await openModded(addressOfNewWith("mine"));
  await screen.findByText("1 entry");
  fireEvent.click(document.querySelector(".plan-mod .out-sign")!);
  await waitFor(() => expect(alerts()).toBe("Your browser could not be opened."));
  choose(presetBox()!, "Name of other, 1 mod");
  expect(alerts()).toBe("");
});
