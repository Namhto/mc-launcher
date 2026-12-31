import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { AddedPacks, Begun, CoreError, Drag, Instance, InstancePack, IrisPlan, PackKind, PackUpdates, Portable, RefusedPack, RunningGame, Task } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { useTasks } from "../tasks/useTasks";
import { isIrisHidden, showIris } from "./hiddenIris";
import { InstancePacks } from "./InstancePacks";

/** What the core has, and what comes of the files that the player chooses or drops. */
let packs: InstancePack[] | CoreError;
let added: AddedPacks | CoreError;
let asked: string[];
/** Which packs have a newer build, whether that was asked anew each time, and what comes of an update. */
let updates: PackUpdates | CoreError;
let isAnew: boolean[];
let updated: Begun | CoreError;
/** Why the core changes nothing, when it does not, and what the packs are like after a change. */
let refusal: CoreError | undefined;
let then: InstancePack[] | undefined;
let icons: ReturnType<typeof iconsInTests>;
/** How many packs the screen knows of before the tab has looked. */
let count: number;
let isOrdered: boolean;
let kind: PackKind;
/** Whether the instance has Iris and Fabric, and what it lacks. */
let hasIris: boolean;
let hasLoader: boolean;
let mods: number;
let irisPlan: IrisPlan | CoreError;
/** What of the instance can go into a preset, and what the player has saved. */
let portable: Portable | CoreError;
let saved: unknown;
/** The commands with the kind of packs that they were for. */
let kinds: string[];
/** All instances, and what is in those that packs can be copied from. */
let instances: Instance[];
let theirs: Record<string, InstancePack[] | CoreError>;
/** The files of those that this instance has already. */
let thereAlready: string[];

const pack = (name: string, more: Partial<InstancePack> = {}): InstancePack => ({ file: `${name}.zip`, name, shownFile: `${name}.zip`, project: null, version: "", stage: null, description: `What ${name} draws`, formats: { from: "15", to: "15" }, otherVersion: null, fault: null, stamp: "1", isOn: true, ...more });
const refuses = (...refused: RefusedPack[]): AddedPacks => ({ begun: null, refused });
const begins: AddedPacks = { begun: { type: "task", data: 7 }, refused: [] };

function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  packs = [pack("Fancy"), pack("Plain")];
  added = begins;
  asked = [];
  count = 2;
  isOrdered = true;
  kind = "resource";
  kinds = [];
  instances = [];
  theirs = {};
  thereAlready = [];
  hasIris = true;
  hasLoader = true;
  mods = 1;
  irisPlan = { type: "ready", data: { addsFabric: true, mods: ["Iris", "Sodium"], bytes: 5_600_000, wakes: 0, replaced: [], problems: [] } };
  showIris("pvp");
  updates = { newer: [], known: [], unknown: [], joined: false };
  isAnew = [];
  updated = { type: "task", data: 7 };
  refusal = undefined;
  then = undefined;
  icons = iconsInTests({ "Fancy.zip": { picture: "data:image/png;base64,AA" } });
  mockIPC((command, args) => {
    if (command === "tasks") return [];
    if (args && "kind" in args) kinds.push(`${command} ${String(args.kind)}`);
    if (command === "icons") return icons.answer(args);
    if (command === "has_iris") return hasIris;
    if (command === "mods_for_preset") return "code" in portable ? fail(portable) : portable;
    if (command === "save_as_preset") {
      saved = args;
      return { id: "pvp" };
    }
    if (command === "instances") return { all: instances, unusable: [] };
    if (command === "packs_of_another") {
      const found = theirs[(args as { from: string }).from]!;
      if ("code" in found) return fail(found);
      return found instanceof Promise ? found : { packs: found, there: thereAlready };
    }
    if (command === "copy_packs") {
      const { from, files } = args as { from: string; files: string[] };
      asked.push(`${from} ${files.join(" ")}`);
      return added;
    }
    if (command === "plan_iris") return "code" in irisPlan ? fail(irisPlan) : irisPlan;
    if (command === "add_iris") {
      asked.push(`add_iris ${(args as { despite: boolean }).despite}`);
      return "code" in updated ? fail(updated) : updated;
    }
    if (command === "instance_packs") return "code" in packs ? fail(packs) : packs;
    if (command === "pack_updates") {
      isAnew.push((args as { anew: boolean }).anew);
      return "code" in updates ? fail(updates) : updates;
    }
    if (command === "update_packs") {
      asked.push(`update_packs ${(args as { project: string | null }).project}`);
      return "code" in updated ? fail(updated) : updated;
    }
    if (command === "change_pack" || command === "move_pack") {
      const { file, change, isUp } = args as { file: string; change?: string; isUp?: boolean };
      asked.push(`${file} ${change ?? (isUp ? "up" : "down")}`);
      if (refusal) return fail(refusal);
      packs = then ?? packs;
      return null;
    }
    if (command === "open_mod_page") {
      asked.push(`open_mod_page ${(args as { project: string }).project}`);
      return null;
    }
    asked.push(`${command} ${(args as { instance: string }).instance}`);
    if (command === "show_packs_folder") return null;
    return "code" in added ? fail(added) : added;
  }, { shouldMockEvents: true });
});

const Tab = ({ game }: { game?: RunningGame }) => <InstancePacks id="pvp" name="PvP" kind={kind} tasks={useTasks()} game={game} isOrdered={isOrdered} version="26.4.1" hasLoader={hasLoader} mods={mods} count={count} onRemoved={() => asked.push("another number")} />;
const settle = () => act(() => new Promise((done) => setTimeout(done, 5)));
const open = async () => {
  const { unmount } = render(<Tab />);
  await settle();
  return unmount;
};
const drag = (data: Drag) => act(() => emit("core-event", { type: "drag", data }));
const send = (more: Partial<Task>) => {
  const data: Task = { id: 7, title: "PvP: adding resource packs", instance: { id: "pvp", work: "packs" }, state: { type: "running" }, stage: "Copying the files", percent: null, doneBytes: null, totalBytes: null, ended: null, ending: null, ...more };
  return act(() => emit("core-event", { type: "task", data }));
};
const names = () => screen.queryAllByRole("rowheader").map((cell) => cell.querySelector(".mod-name")!.textContent);
const choose = async (entry: string, role = "menuitem") => {
  fireEvent.click(screen.getByRole("button", { name: "More for Resource packs" }));
  fireEvent.click(screen.getByRole(role, { name: entry }));
  await settle();
};
/** What the line above the packs says. The other one is for a screen reader alone. */
const news = () => screen.getAllByRole("status")[0]!.textContent;
const heard = () => document.querySelector(".only-heard")!.textContent;
const button = (name: string) => screen.getByRole("button", { name });
const toggle = (name: string) => screen.getByRole("switch", { name });
const press = async (one: HTMLElement) => {
  one.focus();
  fireEvent.click(one);
  await settle();
};
/** The places of the packs from the top, with nothing for those that are off. */
const places = () => [...document.querySelectorAll(".packs-place")].map((cell) => cell.textContent);
const problems = () => screen.getAllByRole("alert").map((one) => one.textContent).join("");
const area = () => document.querySelector(".drop-files");

test("each pack has its name, its description and its picture", async () => {
  await open();

  expect(names()).toEqual(["Fancy", "Plain"]);
  const fancy = screen.getByRole("row", { name: "Fancy" });
  expect(fancy.textContent).toBe("1FancyWhat Fancy drawsAdded by hand");
  expect(fancy.querySelector("img")!.getAttribute("src")).toBe("data:image/png;base64,AA");
  expect(screen.getByRole("row", { name: "Plain" }).querySelector("img")).toBeNull();
  expect(icons.asked).toEqual(["Fancy.zip", "Plain.zip"].map((file) => ({ type: "pack", data: { instance: "pvp", file } })));
});

test("the versions and formats are shown when the player asks for them", async () => {
  packs = [pack("Fancy", { project: "fancy", version: "1.2" }), pack("Newer", { formats: { from: "88.1", to: "104" } }), pack("Silent", { formats: null })];
  await open();
  expect(screen.queryByRole("columnheader", { name: "Pack format" })).toBeNull();

  await choose("Show versions and formats", "menuitemcheckbox");

  expect(screen.getByRole("columnheader", { name: "Pack format" })).toBeTruthy();
  const rows = screen.getAllByRole("row").slice(1);
  const cells = rows.map((row) => [...row.querySelectorAll("td")].slice(1, 3).map((cell) => cell.textContent));
  expect(cells).toEqual([["1.2Fancy.zip", "15"], ["Newer.zip", "88.1–104"], ["Silent.zip", "Not given"]]);
  // In a narrow window it stands below the name.
  expect([...document.querySelectorAll(".mods-narrow")].map((line) => line.textContent)).toEqual(["1.2Fancy.zipPack format: 15", "Newer.zipPack format: 88.1–104", "Silent.zipPack format: Not given"]);
});

test("a pack that the game may not use says why", async () => {
  packs = [pack("Broken", { fault: "damaged", description: "" }), pack("Nested", { fault: "noPack", description: "" }), pack("Odd", { fault: "unclear", description: "" })];
  await open();

  expect([...document.querySelectorAll(".packs-fault")].map((line) => line.textContent)).toEqual([
    "The file is damaged, or another program uses it",
    "The game finds no resource pack in this file",
    "Its description cannot be read, so the game may not use it",
  ]);
});

test("a pack that is made for another version says so, and is turned on like any other", async () => {
  const old = (more: Partial<InstancePack>) => pack("Old", { otherVersion: { age: "tooOld", game: "1.8.9" }, isOn: false, ...more });
  packs = [
    pack("Fancy", { otherVersion: { age: "older", game: "26.3" } }),
    pack("Early", { otherVersion: { age: "newer", game: "26.4" } }),
    pack("Snap", { otherVersion: { age: "older", game: null } }),
    pack("Next", { otherVersion: { age: "newer", game: null } }),
    pack("Bad", { otherVersion: { age: "older", game: "26.3" }, fault: "unclear" }),
    old({}),
    pack("Ancient", { otherVersion: { age: "tooOld", game: null }, isOn: false }),
  ];
  await open();
  const row = await screen.findByRole("row", { name: "Old" });
  const text = (name: string) => screen.getByRole("row", { name }).textContent;
  expect(text("Fancy")).toBe("1FancyMade for 26.3. Some new textures may be missing.May miss textures");
  expect(text("Early")).toBe("2EarlyMade for 26.4. Some of its textures may not show.May miss textures");
  expect(text("Snap")).toBe("3SnapMade for an older game version. Some new textures may be missing.May miss textures");
  expect(text("Next")).toBe("4NextMade for a newer game version. Some of its textures may not show.May miss textures");
  expect(text("Bad")).toBe("5BadIts description cannot be read, so the game may not use itMay miss textures");
  expect(row.textContent).toBe("OldMade for 1.8.9, a much older game version. You can turn it on all the same.Turned offToo old");
  expect(text("Ancient")).toBe("AncientMade for a much older game version. You can turn it on all the same.Turned offToo old");
  expect(screen.getAllByText("Too old")[0]!.className).toContain("mods-newer");

  then = [old({ isOn: true })];
  const toggle = screen.getByRole("switch", { name: "Old" });
  expect(toggle.getAttribute("aria-disabled")).toBeNull();
  fireEvent.click(toggle);
  await waitFor(() => expect(screen.getByRole("row", { name: "Old" }).textContent).toBe("1OldMade for 1.8.9, a much older game version. Many textures may be missing.Too old"));
  expect(asked).toEqual(["Old.zip turnOn"]);
});

test("a pack that leaves with the end of the game is not offered to be turned on", async () => {
  packs = [pack("Old", { otherVersion: { age: "tooOld", game: "1.8.9" }, waiting: "remove" })];
  await open();
  expect(screen.getByText(/^Made for/).textContent).toBe("Made for 1.8.9, a much older game version.");
  expect(screen.queryByText("Too old")).toBeNull();
});

test("a newer build and a file that nobody knows are said beside the hint", async () => {
  const other = { age: "older" as const, game: "26.3" };
  packs = [pack("Fancy", { project: "fancy", otherVersion: other }), pack("Plain", { project: "plain", otherVersion: other })];
  updates = { newer: ["fancy"], known: ["Fancy.zip"], unknown: ["Plain.zip"], joined: false };
  await open();
  await screen.findByText("Update available");
  const state = (name: string) => [...screen.getByRole("row", { name }).querySelectorAll(".mods-state")].map((one) => one.textContent);
  // The newer build may be for this version.
  expect(state("Fancy")).toEqual(["Update available"]);
  expect(state("Plain")).toEqual(["May miss textures", "Not known to Modrinth"]);
});

test("in a version that uses one pack at a time, the player reads where to choose it", async () => {
  packs = [pack("Fancy", { isOn: true }), pack("Plain", { isOn: false })];
  isOrdered = false;
  await open();
  await screen.findByText("This game version uses one pack at a time. Choose it in the game, under Options.");
  expect(screen.queryByRole("switch")).toBeNull();
  expect(screen.queryByRole("button", { name: /^Move/ })).toBeNull();
  expect(screen.getAllByRole("columnheader").map((one) => one.textContent)).toEqual(["Pack", "Status", ""]);
  expect(screen.getByRole("row", { name: "Plain" }).textContent).toBe("PlainWhat Plain drawsAdded by hand");
  // Without a pack in the list there is none to choose.
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "none" } });
  expect(screen.queryByText(/^This game version uses/)).toBeNull();
  expect(screen.queryByText(/^When two packs/)).toBeNull();
});

test("the list can be filtered, and all of it comes back", async () => {
  await open();
  const search = screen.getByRole("searchbox", { name: "Filter resource packs" });

  fireEvent.change(search, { target: { value: " PLA " } });
  expect(names()).toEqual(["Plain"]);
  fireEvent.change(search, { target: { value: "sodium" } });
  expect(screen.getByText("No resource pack here has that in its name.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Show all resource packs" }));

  expect(names()).toEqual(["Fancy", "Plain"]);
  expect(document.activeElement).toBe(search);
});

test("an instance without packs says what they are and offers to add one", async () => {
  packs = [];
  count = 0;
  await open();
  expect(screen.getByText(/^No resource packs yet\./)).toBeTruthy();
  expect(screen.queryByRole("searchbox")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "More for Resource packs" }));
  expect(screen.getAllByRole("menuitem").map((entry) => entry.textContent)).toEqual(["Add a file from this computer", "Copy packs from another instance", "Open the resource packs folder"]);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });

  expect(screen.getAllByRole("link", { name: "Browse packs" }).map((link) => link.getAttribute("href"))).toEqual(["#/add-resource-packs/pvp"]);

  // An empty list has one button.
  expect(screen.queryByRole("button", { name: "Add a file from this computer" })).toBeNull();
  await choose("Add a file from this computer");
  expect(asked).toEqual(["choose_packs pvp"]);
  await send({ percent: 40 });
  // Play says how far it is.
  expect(news()).toBe("");

  packs = [pack("Fancy")];
  await send({ state: { type: "finished" }, stage: "Added: Fancy", ending: 1 });
  await settle();

  expect(names()).toEqual(["Fancy"]);
  expect(news()).toBe("Added: Fancy");
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Resource packs" }));
});

test("files that are no packs are named with the reason, and the first ones only", async () => {
  added = { ...begins, ...refuses({ name: "a.rar", why: "noZip" }, { name: "b.zip", why: "unsafe" }, { name: "c.zip", why: "noPack" }, { name: "d.zip", why: "damaged" }, { name: "e.zip", why: "damaged" }), begun: begins.begun };
  await open();
  await choose("Add a file from this computer");

  expect(problems()).toMatch(/^a\.rar was not added\. A resource pack is a zip file\..*\nb\.zip was not added\. Some of its files .*\nc\.zip was not added, because the game .*\n2 more files were not added\.$/);

  // A closed dialog changes nothing, and the next file does.
  const before = problems();
  added = refuses();
  await choose("Add a file from this computer");
  expect(problems()).toBe(before);
  added = begins;
  await choose("Add a file from this computer");
  expect(problems()).toBe("");
});

test("files are dropped on the window, which says so while they are over it", async () => {
  await open();
  expect(area()).toBeNull();

  await drag("over");
  expect(area()!.textContent).toMatch(/^Let go to add the resource packs/);
  await drag("gone");
  expect(area()).toBeNull();
  expect(asked).toEqual([]);

  await drag("over");
  await drag("dropped");
  await settle();
  expect(area()).toBeNull();
  expect(asked).toEqual(["add_dropped_packs pvp"]);
});

test("what goes wrong is said", async () => {
  const gone: CoreError = { code: "invalidInput", message: "This instance is not there any more." };
  added = gone;
  await open();
  await choose("Add a file from this computer");
  expect(problems()).toBe(gone.message);

  added = begins;
  await choose("Add a file from this computer");
  await send({ state: { type: "failed", error: { code: "storage", message: "The disk is full." } } });
  expect(problems()).toBe("The disk is full.");
  expect(news()).toBe("");

  // One file is refused, and the copy of the other one fails.
  added = { ...begins, refused: [{ name: "a.rar", why: "noZip" }] };
  await choose("Add a file from this computer");
  expect(problems()).toMatch(/^a\.rar was not added\..*\nThe disk is full\.$/);
  added = begins;
  await choose("Add a file from this computer");

  const there = packs;
  packs = { code: "storage", message: "The folder cannot be read." };
  await act(() => window.dispatchEvent(new Event("focus")));
  await settle();
  // What was there is still shown.
  expect(problems()).toBe("The disk is full.The folder cannot be read.");
  expect(names()).toEqual(["Fancy", "Plain"]);

  packs = there;
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await settle();
  expect(problems()).toBe("The disk is full.");
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Resource packs" }));
});

test("a folder that cannot be read is not called empty", async () => {
  packs = { code: "storage", message: "The folder cannot be read." };
  count = 0;
  await open();
  expect(problems()).toBe("The folder cannot be read.");
  expect(screen.queryByText(/^No resource packs yet\./)).toBeNull();
});

test("a pack that was added comes into view, also when the filter hides it", async () => {
  const seen: string[] = [];
  vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (this: Element) {
    seen.push(this.getAttribute("aria-label") ?? this.textContent);
  });
  await open();
  const search = screen.getByRole<HTMLInputElement>("searchbox");
  fireEvent.change(search, { target: { value: "fancy" } });
  await choose("Add a file from this computer");
  // The list can be looked at meanwhile.
  await act(() => window.dispatchEvent(new Event("focus")));
  await settle();
  packs = [pack("Fancy"), pack("Plain"), pack("Yankee"), pack("Zulu")];

  await send({ state: { type: "finished" }, stage: "Added: Yankee, Zulu", ending: 1 });
  await settle();
  expect(search.value).toBe("");
  expect(seen).toEqual(["Yankee"]);

  // One that is there already moves nothing, and a file that the player puts there later neither.
  await choose("Add a file from this computer");
  await send({ id: 7, state: { type: "finished" }, stage: "In this instance already: Zulu", ending: 2 });
  await settle();
  packs = [pack("Another"), ...packs];
  await act(() => window.dispatchEvent(new Event("focus")));
  await settle();
  expect(names()).toContain("Another");
  expect(seen).toEqual(["Yankee"]);

  // The same refusal is news each time, and what was added does not take it out of view.
  added = { ...begins, refused: [{ name: "a.rar", why: "noZip" }] };
  for (const time of [1, 2]) {
    await choose("Add a file from this computer");
    expect(seen.filter((one) => one.startsWith("a.rar"))).toHaveLength(time);
  }
  packs = [...packs, pack("Last")];
  await send({ state: { type: "finished" }, stage: "Added: Last", ending: 3 });
  await settle();
  expect(names()).toContain("Last");
  expect(seen.at(-1)).toMatch(/^a\.rar/);
});

test("the folder opens from the menu", async () => {
  await open();
  await choose("Open the resource packs folder");
  expect(asked).toEqual(["show_packs_folder pvp"]);
});

test("opening the folder leaves what was said about the files", async () => {
  added = { begun: null, refused: [{ name: "a.rar", why: "noZip" }] };
  await open();
  await choose("Add a file from this computer");
  const said = problems();
  expect(said).toContain("a.rar was not added.");

  await choose("Open the resource packs folder");

  expect(problems()).toBe(said);
});

test("a pack that another one took the place of gets its new picture", async () => {
  await open();
  const before = icons.asked.length;
  packs = [{ ...pack("Fancy"), stamp: "2" }, pack("Plain")];

  await act(() => window.dispatchEvent(new Event("focus")));
  await settle();

  expect(icons.asked.slice(before)).toEqual([{ type: "pack", data: { instance: "pvp", file: "Fancy.zip" } }]);
});

const stones = (more: Partial<InstancePack> = {}) => pack("Stones", { project: "stones", version: "7", ...more });
const trees = (more: Partial<InstancePack> = {}) => pack("Trees", { project: "trees", version: "1", ...more });
/** What the status of each pack says. */
const states = () => [...document.querySelectorAll(".mods-state")].map((one) => one.textContent);
const comeBack = async () => {
  await act(() => window.dispatchEvent(new Event("focus")));
  await settle();
};
const ofUpdate = (project: string | null = null) => ({ instance: { id: "pvp", work: "updatePacks" as const, project } });

test("each pack says whether it is up to date", async () => {
  packs = [stones(), trees(), pack("Third", { project: "third" }), pack("Fourth", { project: "fourth" }), pack("Mine")];
  updates = { newer: ["trees", "third"], known: ["Stones.zip", "Trees.zip"], unknown: ["Third.zip"], joined: false };
  await open();

  // Another file than the lockfile says is no older build of that pack.
  expect(states()).toEqual(["Up to date", "Update available", "Not known to Modrinth", "Looking for updates", "Added by hand"]);
  expect(isAnew).toEqual([false]);
  expect(document.querySelector(".instance-mods-notice p")!.textContent).toBe("1 update available. Trees");
  // Each can be removed at least.
  const menus = screen.getAllByRole("button", { name: /^More for / }).map((one) => one.getAttribute("aria-label"));
  expect(menus).toEqual(["More for Resource packs", "More for Stones", "More for Trees", "More for Third", "More for Fourth", "More for Mine"]);
  fireEvent.click(screen.getByRole("button", { name: "More for Stones" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Open its page on Modrinth" }));
  expect(asked).toEqual(["open_mod_page stones"]);

  // Without an answer they are there all the same.
  updates = { code: "network", message: "You are offline." };
  await comeBack();
  expect(problems()).toBe("You are offline.");
  expect(states()).toEqual(["Installed", "Installed", "Installed", "Installed", "Added by hand"]);
  updates = { newer: [], known: ["Stones.zip", "Trees.zip"], unknown: [], joined: false };
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await settle();
  expect(problems()).toBe("");
  expect(states().slice(0, 2)).toEqual(["Up to date", "Up to date"]);
});

test("one pack or all of them are updated", async () => {
  packs = [stones(), trees()];
  updates = { newer: ["stones", "trees"], known: ["Stones.zip", "Trees.zip"], unknown: [], joined: false };
  await open();
  const all = screen.getByRole("button", { name: "Update all" });
  expect(screen.getByText("2 updates available.")).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "More for Trees" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Update this pack" }));
  await settle();
  expect(asked).toEqual(["update_packs trees"]);
  await send({ ...ofUpdate("trees"), percent: 40 });
  expect(states()).toEqual(["Update available", "Updating 40%"]);
  // One update waits for the other.
  fireEvent.click(all);
  expect(asked).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "More for Stones" }));
  expect(screen.queryByRole("menuitem", { name: "Update this pack" })).toBeNull();
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });

  // The new file has no newer build, also before Modrinth has said so.
  const row = screen.getByRole("row", { name: "Trees" });
  packs = [stones(), trees({ file: "Trees 2.zip" })];
  updates = new Promise(() => {}) as unknown as PackUpdates;
  await send({ ...ofUpdate("trees"), state: { type: "finished" }, stage: "Updated: Trees", ending: 1 });
  await settle();
  expect(states()).toEqual(["Update available", "Looking for updates"]);
  expect(screen.getByRole("row", { name: "Trees" })).toBe(row);
  expect(news()).toBe("Updated: Trees");

  all.focus();
  fireEvent.click(all);
  await settle();
  expect(asked.at(-1)).toBe("update_packs null");
  await send({ ...ofUpdate(), percent: 5 });
  expect(screen.getByRole("button", { name: "Updating 5%: Resource packs. Open tasks" })).toBe(all);
  updates = { newer: [], known: ["Stones.zip", "Trees 2.zip"], unknown: [], joined: false };
  await send({ ...ofUpdate(), state: { type: "finished" }, stage: "Updated: Stones", ending: 2 });
  await settle();
  expect(states()).toEqual(["Up to date", "Up to date"]);
  // Its button is gone, and the keyboard stays here.
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Resource packs" }));
});

test("why an update did not begin or failed is said", async () => {
  packs = [stones()];
  updates = { newer: ["stones"], known: ["Stones.zip"], unknown: [], joined: false };
  updated = { type: "inTheWay", data: "game" };
  await open();
  const all = () => screen.getByRole("button", { name: "Update all" });
  fireEvent.click(all());
  await settle();
  expect(problems()).toBe("The game of this instance is running. Stop it first, then try again.");

  updated = { type: "task", data: 7 };
  fireEvent.click(all());
  await settle();
  expect(problems()).toBe("");
  await send({ ...ofUpdate(), state: { type: "failed", error: { code: "network", message: "Modrinth is busy." } } });
  expect(problems()).toBe("Modrinth is busy.");
  expect(all()).toBeTruthy();
});

test("the player can ask for updates anew, and reads when there are none", async () => {
  packs = [stones()];
  updates = { newer: [], known: ["Stones.zip"], unknown: [], joined: false };
  await open();
  expect(news()).toBe("");
  await choose("Check for updates now");
  expect(isAnew).toEqual([false, true]);
  expect(news()).toBe("No newer versions found.");
  // Nobody has asked for this one.
  await comeBack();
  expect(isAnew).toEqual([false, true, false]);
  expect(news()).toBe("");
});

test("a pack that Modrinth knows gets its name without another word", async () => {
  packs = [pack("my stones")];
  let answer: (updates: PackUpdates) => void = () => {};
  updates = new Promise((done) => (answer = done)) as unknown as PackUpdates;
  await open();
  expect(names()).toEqual(["my stones"]);

  packs = [stones({ file: "my stones.zip" })];
  answer({ newer: [], known: ["my stones.zip"], unknown: [], joined: true });
  await settle();
  expect(names()).toEqual(["Stones"]);
  expect(states()).toEqual(["Up to date"]);
});

const three = () => [pack("Fancy"), pack("Plain"), pack("Third", { isOn: false })];

test("the packs that are on have a place, which the buttons change", async () => {
  packs = three();
  await open();
  expect(places()).toEqual(["1", "2", ""]);
  expect(screen.getByText("When two packs change the same texture, the one higher in the list wins.")).toBeTruthy();
  // Nothing is above the first one or below the last one.
  expect(button("Move Fancy up").getAttribute("aria-disabled")).toBe("true");
  await press(button("Move Fancy up"));
  await press(button("Move Plain down"));
  expect(asked).toEqual([]);
  expect(heard()).toBe("");

  then = [pack("Plain"), pack("Fancy"), pack("Third", { isOn: false })];
  await press(button("Move Plain up"));

  expect(asked).toEqual(["Plain.zip up"]);
  expect(names()).toEqual(["Plain", "Fancy", "Third"]);
  expect(heard()).toBe("Plain is 1 of 2");
  // It keeps the keyboard, also where nothing is above it any more.
  expect(document.activeElement).toBe(button("Move Plain up"));
});

test("the arrow keys move a pack as well, and take the keyboard along", async () => {
  packs = three();
  await open();
  const down = button("Move Fancy down");
  down.focus();
  // The page does not move.
  expect(fireEvent.keyDown(down, { key: "ArrowUp" })).toBe(false);
  expect(asked).toEqual([]);
  then = [pack("Plain"), pack("Fancy"), pack("Third", { isOn: false })];
  fireEvent.keyDown(down, { key: "ArrowDown" });
  await settle();

  expect(asked).toEqual(["Fancy.zip down"]);
  expect(heard()).toBe("Fancy is 2 of 2");
  expect(document.activeElement).toBe(button("Move Fancy down"));
  expect(fireEvent.keyDown(down, { key: "Tab" })).toBe(true);
});

test("the filter leaves the places as they are", async () => {
  packs = three();
  await open();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "plain" } });
  expect(places()).toEqual(["2"]);
  await press(button("Move Plain up"));
  expect(asked).toEqual(["Plain.zip up"]);
});

test("a pack is turned on and off, and the switch says so at once", async () => {
  packs = three();
  await open();
  expect(states()).toEqual(["Added by hand", "Added by hand", "Turned off"]);
  then = [pack("Third"), pack("Fancy"), pack("Plain")];
  toggle("Third").focus();
  fireEvent.click(toggle("Third"));
  expect(toggle("Third").getAttribute("aria-checked")).toBe("true");
  expect(toggle("Third").getAttribute("aria-disabled")).toBe("true");
  await settle();
  expect(asked).toEqual(["Third.zip turnOn"]);
  expect(names()).toEqual(["Third", "Fancy", "Plain"]);
  expect(heard()).toBe("Third is 1 of 3");
  expect(document.activeElement).toBe(toggle("Third"));

  // One that cannot be changed is as before, and the reason stands above the list.
  refusal = { code: "instanceBusy", message: "Something else goes on." };
  await press(toggle("Fancy"));
  expect(asked).toEqual(["Third.zip turnOn", "Fancy.zip turnOff"]);
  expect(toggle("Fancy").getAttribute("aria-checked")).toBe("true");
  expect(problems()).toBe("Something else goes on.");
  // The next one that works takes it away.
  refusal = undefined;
  await press(button("Move Fancy down"));
  expect(problems()).toBe("");
});

test("one pack alone has no order", async () => {
  packs = [pack("Fancy"), pack("Third", { isOn: false })];
  await open();
  expect(places()).toEqual(["1", ""]);
  expect(screen.queryByText(/the one higher in the list wins/)).toBeNull();
});

const running: RunningGame = { instance: "pvp", name: "PvP", colour: "violet", since: 1, stopping: false };

test("while the game runs the order stays, and what the player does waits", async () => {
  packs = [
    pack("Fancy", { waiting: "turnOff" }),
    pack("Plain", { waiting: "remove" }),
    pack("Third", { isOn: false, waiting: "turnOn" }),
    pack("Fourth", { isOn: false }),
  ];
  const { rerender } = render(<Tab game={running} />);
  await settle();
  expect(states()).toEqual(["Turned off once the game has ended", "Removed once the game has ended", "Turned on once the game has ended", "Turned off"]);
  expect(["Fancy", "Third", "Fourth"].map((name) => toggle(name).getAttribute("aria-checked"))).toEqual(["false", "true", "false"]);
  const down = button("Move Fancy down");
  expect(down.title).toBe("While the game runs, change the order in the game, or here once it has ended.");
  expect(document.querySelector(".packs-order")!.textContent).toBe(down.title);
  await press(down);
  expect(asked).toEqual([]);

  // The player thinks better of it.
  then = [pack("Fancy"), pack("Plain"), pack("Third", { isOn: false }), pack("Fourth", { isOn: false })];
  await press(button("Keep Plain"));
  expect(asked).toEqual(["Plain.zip keep"]);
  expect(document.activeElement).toBe(screen.getByRole("row", { name: "Plain" }));

  // The game has turned one on, and says so at its end.
  packs = [pack("Fourth"), pack("Fancy"), pack("Plain"), pack("Third", { isOn: false })];
  rerender(<Tab />);
  await settle();
  expect(names()).toEqual(["Fourth", "Fancy", "Plain", "Third"]);
  packs = [pack("Fancy", { waiting: "turnOff" })];
  fireEvent.focus(window);
  await settle();
  expect(states()).toEqual(["Turned off when you play next"]);
});

test("a pack that is taken back into the instance keeps its button when that fails", async () => {
  packs = [pack("Plain", { waiting: "remove" })];
  refusal = { code: "instanceBusy", message: "Something else goes on." };
  await open();
  await press(button("Keep Plain"));
  expect(document.activeElement).toBe(button("Keep Plain"));
  expect(problems()).toBe("Something else goes on.");
});

test.each(["launch", "updatePacks"] as const)("the switches and the order wait for %s", async (work) => {
  await open();
  await send({ instance: { id: "pvp", work } });
  const why = work === "launch" ? "This waits until the game has started." : "This waits until the packs are updated.";
  for (const one of [toggle("Fancy"), button("Move Fancy down")]) {
    expect([one.title, one.getAttribute("aria-disabled")]).toEqual([why, "true"]);
    await press(one);
  }
  expect(asked).toEqual([]);
});

const remove = async (name: string) => {
  fireEvent.click(button(`More for ${name}`));
  fireEvent.click(screen.getByRole("menuitem", { name: "Remove" }));
  await settle();
};

test("a pack is removed once the player has said yes", async () => {
  packs = three();
  await open();
  await remove("Fancy");
  expect(screen.getByRole("dialog", { name: "Remove Fancy?" }).textContent).toContain("Its file goes to the recycle bin. You can get it back from there.");
  fireEvent.click(button("Cancel"));
  await settle();
  expect(asked).toEqual([]);

  await remove("Fancy");
  refusal = { code: "storage", message: "The recycle bin is full." };
  fireEvent.click(button("Remove"));
  await settle();
  expect(screen.getByRole("dialog").textContent).toContain("The recycle bin is full.");
  refusal = undefined;
  then = [pack("Plain"), pack("Third", { isOn: false })];
  fireEvent.click(button("Remove"));
  await settle();

  expect(asked).toEqual(["Fancy.zip remove", "Fancy.zip remove", "another number"]);
  expect(news()).toBe("Removed: Fancy");
  expect(names()).toEqual(["Plain", "Third"]);
  // The next row has the keyboard.
  expect(document.activeElement).toBe(screen.getByRole("row", { name: "Plain" }));
});

test("while the game runs a removed pack says in its row that it goes later", async () => {
  render(<Tab game={running} />);
  await settle();
  await remove("Fancy");
  expect(screen.getByRole("dialog").textContent).toContain("Its file goes to the recycle bin once the game has ended.");
  then = [pack("Fancy", { waiting: "remove" }), pack("Plain")];
  fireEvent.click(button("Remove"));
  await settle();
  expect(news()).toBe("");
  expect(document.activeElement).toBe(screen.getByRole("row", { name: "Fancy" }));
  expect(button("Keep Fancy")).toBeTruthy();
});

test("shader packs have their own words", async () => {
  kind = "shader";
  isOrdered = false;
  const plain = { description: "", formats: null, isOn: false };
  packs = [pack("Mist", { ...plain, project: "mist", version: "1.2", isOn: true }), pack("Mine", plain), pack("Bricks", { ...plain, fault: "noPack" })];
  icons = iconsInTests({ mist: { picture: "data:image/png;base64,AA" } });
  added = { ...begins, ...refuses({ name: "Bricks.zip", why: "noPack" }, { name: "a.rar", why: "noZip" }), begun: begins.begun };
  await open();

  expect(names()).toEqual(["Mist", "Mine", "Bricks"]);
  expect(screen.getByText("Iris uses one shader pack at a time. When you turn one on, the others go off.")).toBeTruthy();
  expect(screen.queryByText(/Iris runs on|Waits for Iris/)).toBeNull();
  // They have no order.
  expect(screen.getAllByRole("switch")).toHaveLength(3);
  expect(screen.queryByRole("button", { name: /^Move / })).toBeNull();
  expect(screen.getByRole("row", { name: "Bricks" }).textContent).toContain("Iris finds no shader pack in this file");
  // A shader pack has no picture of its own, so it has the one of its project.
  expect(icons.asked).toEqual([{ type: "project", data: "mist" }]);
  expect(screen.getByRole("row", { name: "Mist" }).querySelector("img")).toBeTruthy();
  expect(screen.getByRole("link", { name: "Browse packs" }).getAttribute("href")).toBe("#/add-shader-packs/pvp");
  expect(screen.getByRole("searchbox", { name: "Filter shader packs" })).toBeTruthy();

  const menu = async (entry: string, role = "menuitem") => {
    fireEvent.click(button("More for Shader packs"));
    fireEvent.click(screen.getByRole(role, { name: entry }));
    await settle();
  };
  await menu("Show versions", "menuitemcheckbox");
  expect(screen.queryByText("Pack format")).toBeNull();
  await menu("Open the shader packs folder");
  await menu("Add a file from this computer");
  expect(asked).toEqual(["show_packs_folder pvp", "choose_packs pvp"]);
  expect(problems()).toMatch(/^Bricks\.zip was not added, because Iris .*\na\.rar was not added\. A shader pack is a zip file\./);
  await drag("over");
  expect(area()!.textContent).toMatch(/^Let go to add the shader packs/);
});

test("an instance without shader packs says what they are and what they need", async () => {
  isShaderTab([]);
  hasIris = false;
  await open();
  expect(screen.getByText(/^No shader packs yet\. They change light/)).toBeTruthy();
  expect(needs()!.textContent).toMatch(/^Shader packs need/);
});

/** The tab of the shader packs, with these in it. */
const isShaderTab = (there: InstancePack[]) => {
  kind = "shader";
  isOrdered = false;
  packs = there;
  count = there.length;
};
const needs = () => screen.queryByRole("region", { name: "What shader packs need" });
const irisTask = { id: 7, title: "PvP: adding Iris", instance: { id: "pvp", work: "mods", project: "YL57xq9U" } } as const;

test("a vanilla instance says why it ignores shader packs, and one press adds all that they need", async () => {
  isShaderTab([pack("Mist"), pack("Off", { isOn: false }), pack("Broken", { isOn: false, fault: "noPack" }), pack("Gone", { isOn: false, waiting: "remove" })]);
  hasIris = false;
  hasLoader = false;
  await open();

  expect(needs()!.querySelector("p")!.textContent).toBe(
    "Shader packs need Iris, and Iris runs on FabricUntil Iris is there, the game ignores shader packs. Your worlds, settings and resource packs stay as they are. 5.3 MB to download.",
  );
  expect(screen.getByRole("row", { name: "Mist" }).textContent).toContain("Waits for Iris");
  // They have something else to say.
  expect(screen.getAllByText("Waits for Iris")).toHaveLength(1);
  // The switches work the same without Iris.
  expect(screen.getByText(/^Iris uses one shader pack/)).toBeTruthy();

  await press(button("Add Fabric, Iris and Sodium"));
  expect(asked).toEqual(["add_iris false"]);
  await send({ ...irisTask, percent: 40 });
  expect(needs()!.querySelector("button")!.textContent).toBe("Adding mods 40%");
  expect(screen.queryByRole("button", { name: "Keep it vanilla" })).toBeNull();
  hasIris = true;
  await send({ ...irisTask, state: { type: "finished" }, stage: "Added", ended: 5, ending: 1 });
  await settle();

  expect(needs()).toBeNull();
  expect(news()).toBe("Added");
  expect(screen.queryByText("Waits for Iris")).toBeNull();
  expect(screen.getByText(/^Iris uses one shader pack/)).toBeTruthy();
  // The button had the keyboard.
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Shader packs" }));
});

test("what is said before Iris comes depends on what is there", async () => {
  isShaderTab([]);
  hasIris = false;
  const comes = { addsFabric: false, mods: ["Iris", "Sodium"], bytes: 1024 * 1024, wakes: 0, replaced: [], problems: [] };
  const says = async (plan: IrisPlan) => {
    irisPlan = plan;
    fireEvent(window, new Event("focus"));
    await settle();
    return [needs()!.querySelector("p > span")!.textContent, ...[...needs()!.querySelectorAll("button, a")].map((one) => one.textContent)];
  };
  await open();
  const ignored = "Until Iris is there, the game ignores shader packs.";
  expect(await says({ type: "ready", data: comes })).toEqual([`${ignored} 1.0 MB to download.`, "Not now", "Add Iris and Sodium"]);
  expect(needs()!.querySelector("strong")!.textContent).toBe("Shader packs need the mod Iris");
  expect(await says({ type: "ready", data: { ...comes, mods: ["Iris"], bytes: 0 } })).toEqual([ignored, "Not now", "Turn on Iris"]);
  expect(await says({ type: "ready", data: { ...comes, addsFabric: true, mods: [], bytes: 0, wakes: 2 } })).toEqual([`${ignored} 2 other mods in this instance will load as well.`, "Not now", "Add Fabric"]);
  const another = "A new instance can have another version.";
  const against = { type: "incompatible", data: { one: { project: "lamps", name: "Lamps" }, other: { project: "AANobbMI", name: "Sodium" } } } as const;
  expect((await says({ type: "ready", data: { ...comes, problems: [against] } }))[0]).toContain("Lamps and Sodium do not work together.");
  expect(await says({ type: "ready", data: { ...comes, replaced: ["Iris"] } })).toEqual([`${ignored} The Iris that is here is for another game version and will be turned off. 1.0 MB to download.`, "Not now", "Add Iris and Sodium"]);
  expect((await says({ type: "ready", data: { ...comes, replaced: ["Iris", "Sodium"] } }))[0]).toContain("The Iris and Sodium that are here are for another game version and will be turned off.");
  const beta = { type: "unfinished", data: { needed: { project: "YL57xq9U", name: "Iris" }, stage: "beta" } } as const;
  expect((await says({ type: "ready", data: { ...comes, problems: [beta] } }))[0]).toBe(`${ignored} Iris has only a beta for this game version. 1.0 MB to download.`);
  await press(button("Add Iris and Sodium"));
  // The player has read it.
  expect(asked).toEqual(["add_iris true"]);

  expect(await says({ type: "noBuild", data: ["Sodium"] })).toEqual([`Sodium has no build for 26.4.1, so the game ignores shader packs here. ${another}`, "New instance with mods"]);
  expect(await says({ type: "noBuild", data: ["Iris", "Sodium"] })).toEqual([`Iris and Sodium have no build for 26.4.1, so the game ignores shader packs here. ${another}`, "New instance with mods"]);
  expect(await says({ type: "noFabric" })).toEqual([`Fabric does not support 26.4.1, so the game ignores shader packs here. ${another}`, "New instance with mods"]);
});

test("without an answer from Modrinth the player can ask again", async () => {
  isShaderTab([]);
  hasIris = false;
  irisPlan = { code: "network", message: "No answer." };
  updates = { code: "network", message: "No answer." };
  await open();
  // It is said once for both questions.
  expect(problems()).toBe("No answer.");
  expect([...needs()!.querySelectorAll("button")].map((one) => one.textContent)).toEqual(["Not now"]);
  updates = { code: "network", message: "Too many questions." };
  await press(button("Try again"));
  expect(problems()).toBe("Too many questions.\nNo answer.");
  updates = { newer: [], known: [], unknown: [], joined: false };
  irisPlan = { type: "noBuild", data: ["Iris"] };
  await press(button("Try again"));
  expect(needs()!.textContent).toContain("Iris has no build for 26.4.1");
  expect(problems()).toBe("");
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Shader packs" }));
});

test("one shader pack is on at a time, and all of them can be off", async () => {
  isShaderTab([pack("Fog"), pack("Mist", { isOn: false })]);
  await open();
  const on = () => screen.getAllByRole("switch").map((one) => one.getAttribute("aria-checked"));
  expect(on()).toEqual(["true", "false"]);
  expect(screen.getByRole("row", { name: "Mist" }).textContent).toContain("Turned off");

  // The other one goes off with the press, before the core has answered.
  then = [pack("Fog", { isOn: false }), pack("Mist")];
  fireEvent.click(screen.getByRole("switch", { name: "Mist" }));
  expect(on()).toEqual(["false", "true"]);
  await settle();
  expect(on()).toEqual(["false", "true"]);
  then = [pack("Fog", { isOn: false }), pack("Mist", { isOn: false })];
  await press(screen.getByRole("switch", { name: "Mist" }));
  expect(on()).toEqual(["false", "false"]);
  expect(asked).toEqual(["Mist.zip turnOn", "Mist.zip turnOff"]);
  expect(screen.getByText("No shader pack is on, so the game draws without shaders. Turn on the one that you want to use.")).toBeTruthy();
  expect(screen.queryByText(/^Iris uses one shader pack/)).toBeNull();

  // Of two that are turned on at once, the last one counts.
  then = [pack("Fog", { isOn: false }), pack("Mist")];
  fireEvent.click(screen.getByRole("switch", { name: "Fog" }));
  fireEvent.click(screen.getByRole("switch", { name: "Mist" }));
  expect(on()).toEqual(["false", "true"]);
  await settle();
  expect(on()).toEqual(["false", "true"]);
});

test("a single shader pack says when it is not on, and what its removal does when it is", async () => {
  isShaderTab([pack("Mist", { isOn: false })]);
  await open();
  const line = () => screen.queryByText(/^No shader pack is on/);
  expect(line()).toBeTruthy();
  const question = async () => {
    await press(button("More for Mist"));
    await press(screen.getByRole("menuitem", { name: "Remove" }));
    const said = [...screen.getByRole("dialog").querySelectorAll("p")].map((one) => one.textContent).filter(Boolean);
    await press(button("Cancel"));
    return said;
  };
  const bin = "Its file goes to the recycle bin. You can get it back from there.";
  expect(await question()).toEqual([bin]);
  then = [pack("Mist")];
  await press(screen.getByRole("switch", { name: "Mist" }));
  expect(line()).toBeNull();
  expect(screen.queryByText(/^Iris uses one shader pack/)).toBeNull();
  expect(await question()).toEqual([bin, "It is the one in use. Without it, the game draws without shaders until you turn on another one."]);
});

test("what is said about Iris can be put away and comes back from the menu", async () => {
  isShaderTab([pack("Mist")]);
  hasIris = false;
  hasLoader = false;
  await open();
  await press(button("Keep it vanilla"));
  expect(needs()).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Shader packs" }));
  expect(screen.getByText("Shader packs need the mod Iris.")).toBeTruthy();
  expect(screen.getByText("Waits for Iris")).toBeTruthy();
  // Of another instance nobody has said that.
  expect(isIrisHidden("other")).toBe(false);

  await press(button("More for Shader packs"));
  await press(screen.getByRole("menuitem", { name: "Set up Iris" }));
  expect(button("Add Fabric, Iris and Sodium")).toBeTruthy();
  // A resource pack needs nothing.
  await press(button("More for Shader packs"));
  expect(screen.queryByRole("menuitem", { name: "Set up Iris" })).toBeNull();
});

test("why Iris was not added is said", async () => {
  isShaderTab([]);
  hasIris = false;
  updated = { type: "inTheWay", data: "copy" };
  await open();
  await press(button("Add Fabric, Iris and Sodium"));
  expect(problems()).not.toBe("");
  updated = { type: "task", data: 7 };
  await press(button("Add Fabric, Iris and Sodium"));
  expect(problems()).toBe("");
  await send({ ...irisTask, state: { type: "failed", error: { code: "unavailable", message: "The file did not come. Nothing was added." } }, ended: 5, ending: 1 });
  await settle();
  expect(problems()).toContain("Nothing was added.");
  expect(button("Add Fabric, Iris and Sodium").getAttribute("aria-disabled")).not.toBe("true");
});

test("all that is done with shader packs is done with shader packs", async () => {
  kind = "shader";
  isOrdered = false;
  packs = [pack("Mist", { project: "mist", isOn: false }), pack("Mine", { isOn: false }), pack("Gone", { isOn: false, waiting: "remove" })];
  updates = { newer: ["mist"], known: ["Mist.zip"], unknown: [], joined: false };
  await open();

  await press(button("Update all"));
  await press(button("Keep Gone"));
  await press(button("More for Mine"));
  await press(screen.getByRole("menuitem", { name: "Remove" }));
  await press(button("Remove"));
  await press(button("More for Shader packs"));
  await press(screen.getByRole("menuitem", { name: "Add a file from this computer" }));
  await press(button("More for Shader packs"));
  await press(screen.getByRole("menuitem", { name: "Open the shader packs folder" }));
  await drag("over");
  await drag("dropped");
  await settle();

  expect(asked).toEqual(expect.arrayContaining(["update_packs null", "Gone.zip keep", "Mine.zip remove", "choose_packs pvp", "show_packs_folder pvp", "add_dropped_packs pvp"]));
  const commands = ["add_dropped_packs", "change_pack", "choose_packs", "instance_packs", "pack_updates", "show_packs_folder", "update_packs"];
  expect([...new Set(kinds)].sort()).toEqual(commands.map((command) => `${command} shader`));
});

/** What the dialog finds: the instances, and the packs of each. */
const others = (all: [string, number][], of: Record<string, InstancePack[] | CoreError>) => {
  instances = all.map(([name, packs]) => ({ id: name.toLowerCase(), name, game: { version: "1.20.1", type: "release" }, resourcePacks: packs, shaderPacks: packs }) as Instance);
  theirs = of;
};
const boxes = () => screen.getAllByRole<HTMLInputElement>("checkbox").filter((box) => box.closest("li")).map((box) => `${box.closest("li")!.textContent}${box.disabled ? " (off)" : ""}${box.checked ? " (ticked)" : ""}`);
const box = (name: RegExp) => screen.getByRole("checkbox", { name });
const status = () => [...screen.getByRole("dialog").querySelectorAll("[role=status]")].map((one) => one.textContent).join("");
const openCopy = async (list = "Resource packs") => {
  fireEvent.click(button(`More for ${list}`));
  await press(screen.getByRole("menuitem", { name: "Copy packs from another instance" }));
};

test("packs are picked from another instance, and each says how it goes with this game", async () => {
  packs = [pack("Fancy")];
  thereAlready = ["Fancy, as there.zip"];
  others([["PvP", 1], ["Empty", 0], ["Survival", 6], ["Skyblock", 1]], {
    survival: [
      pack("Fancy, as there"),
      pack("Old", { otherVersion: { age: "tooOld", game: "1.8.9" } }),
      pack("Folder", { fault: "noZip" }),
      pack("Broken", { fault: "damaged" }),
      pack("Odd", { fault: "unclear", description: "" }),
      pack("Plain", { description: "" }),
    ],
    skyblock: [pack("Clouds")],
  });
  await open();
  await openCopy();

  const from = screen.getByRole("combobox", { name: "Copy from" });
  expect(from.textContent).toBe("Survival");
  // The question is there before its first field is.
  expect(document.activeElement).toBe(from);
  expect(screen.getByRole("dialog").textContent).toContain("What you copy is turned on and goes to the top of the list.");
  // What the player should know is not grey like the words of the pack.
  const hints = [...screen.getByRole("dialog").querySelectorAll(".copy-packs-hint")].map((one) => one.closest("li")!.textContent.split(" ")[0]);
  expect(hints).toEqual(["Old", "Odd"]);
  expect(boxes()).toEqual([
    "Fancy, as there In this instance already (off)",
    "Old Too old · Made for 1.8.9, a much older game version.",
    "Folder It is a folder, and only zip files can be copied (off)",
    "Broken The file is damaged, or another program uses it (off)",
    "Odd Its description cannot be read, so the game may not use it",
    "Plain ",
  ]);
  await press(button("Copy packs"));
  expect(problems()).toContain("Tick the packs that you want to copy.");
  fireEvent.click(box(/^Plain/));
  expect(problems()).not.toContain("Tick");
  fireEvent.click(box(/^Old/));
  fireEvent.click(box(/^Odd/));
  fireEvent.click(box(/^Odd/));
  await press(button("Copy packs"));
  // In the order of the list, and the task says how it goes.
  expect(asked).toEqual(["survival Old.zip Plain.zip"]);
  expect(screen.queryByRole("dialog")).toBeNull();
  await send({ state: { type: "finished" }, stage: "Added: Old, Plain" });
  expect(news()).toBe("Added: Old, Plain");
});

test("one box ticks all packs that can be copied, and none at first", async () => {
  others([["Survival", 3], ["Skyblock", 1]], {
    survival: [pack("Fancy"), pack("Folder", { fault: "noZip" }), pack("Plain")],
    skyblock: [pack("Clouds")],
  });
  await open();
  await openCopy();

  const all = () => screen.getByRole<HTMLInputElement>("checkbox", { name: "All packs that can be copied" });
  const ticked = () => boxes().filter((one) => one.endsWith("(ticked)")).map((one) => one.split(" ")[0]);
  const how = () => [all().checked, all().indeterminate, ticked()];
  expect(how()).toEqual([false, false, []]);
  fireEvent.click(all());
  expect(how()).toEqual([true, false, ["Fancy", "Plain"]]);
  fireEvent.click(box(/^Fancy/));
  expect(how()).toEqual([false, true, ["Plain"]]);
  fireEvent.click(all());
  expect(ticked()).toEqual(["Fancy", "Plain"]);
  fireEvent.click(all());
  expect(how()).toEqual([false, false, []]);
  fireEvent.click(all());
  await press(button("Copy packs"));
  expect(asked).toEqual(["survival Fancy.zip Plain.zip"]);

  // One pack alone needs no second box.
  await openCopy();
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Skyblock/ }));
  expect(boxes()).toEqual(["Clouds What Clouds draws"]);
  expect(screen.queryByRole("checkbox", { name: "All packs that can be copied" })).toBeNull();
});

const SAVE_PACKS = "Save these packs as a preset";

test("without Fabric the packs become a preset from their own tab", async () => {
  hasLoader = false;
  portable = { mods: [], pinned: [], local: [], off: [], libraries: false, strays: [], packs: [{ kind: "resource", known: ["Fancy"], local: ["own.zip"], off: [] }] };
  await open();
  await choose(SAVE_PACKS);

  const dialog = screen.getByRole("dialog", { name: SAVE_PACKS });
  expect(dialog.textContent).toContain("1 pack goes into the preset: Fancy");
  expect(dialog.textContent).toContain("Added by hand, so a preset cannot hold them: own.zip");
  expect(dialog.textContent).not.toContain("mods");
  await press(button("Save"));
  expect(saved).toEqual({ instance: "pvp", name: "PvP", of: "packs" });
  expect(window.location.hash).toBe("#/preset/pvp");
});

test("mods that wait for Fabric stay out of a preset that the player asks for at the packs", async () => {
  hasLoader = false;
  portable = { mods: ["Jade"], pinned: [], local: ["mine.jar"], off: [], libraries: false, strays: [], packs: [{ kind: "resource", known: ["Fancy"], local: [], off: [] }] };
  await open();
  await choose(SAVE_PACKS);

  const dialog = screen.getByRole("dialog", { name: SAVE_PACKS });
  expect(dialog.textContent).toContain("1 pack goes into the preset: Fancy");
  expect(dialog.textContent).not.toMatch(/Jade|mine\.jar/);
  await press(button("Save"));
  expect(saved).toEqual({ instance: "pvp", name: "PvP", of: "packs" });
});

test("packs that no preset can hold are named, and why nothing can be saved is said", async () => {
  hasLoader = false;
  portable = { mods: [], pinned: [], local: [], off: [], libraries: false, strays: [], packs: [{ kind: "resource", known: [], local: ["own.zip"], off: ["Plain"] }] };
  await open();
  await choose(SAVE_PACKS);
  const dialog = screen.getByRole("dialog", { name: SAVE_PACKS });
  expect(dialog.textContent).toContain("None of these packs can go into a preset.");
  expect(dialog.textContent).toContain("own.zip");
  expect(dialog.textContent).toContain("Turned off, so they stay out: Plain");
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  await press(button("Close"));

  portable = { code: "storage", message: "The folder cannot be read." };
  await choose(SAVE_PACKS);
  expect(problems()).toContain("The folder cannot be read.");
});

test("where the Mods tab offers it, and without a pack, the tab does not offer a preset", async () => {
  await open();
  fireEvent.click(button("More for Resource packs"));
  expect(screen.queryByRole("menuitem", { name: SAVE_PACKS })).toBeNull();
  cleanup();

  // Without a mod that tab does not.
  mods = 0;
  await open();
  fireEvent.click(button("More for Resource packs"));
  screen.getByRole("menuitem", { name: SAVE_PACKS });
  cleanup();

  hasLoader = false;
  packs = [];
  count = 0;
  await open();
  fireEvent.click(button("More for Resource packs"));
  expect(screen.queryByRole("menuitem", { name: SAVE_PACKS })).toBeNull();
});

test("another instance is chosen by its name, version and number of packs, and nothing stays ticked", async () => {
  others([["Survival", 2], ["Skyblock", 1]], { survival: [pack("Fancy"), pack("Plain")], skyblock: [pack("Clouds")] });
  await open();
  await openCopy();
  fireEvent.click(box(/^Fancy/));
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  expect(screen.getAllByRole("option").map((one) => one.textContent)).toEqual(["Survival 1.20.1, 2 packs", "Skyblock 1.20.1, 1 pack"]);
  theirs.skyblock = new Promise(() => {}) as never;
  await press(screen.getByRole("option", { name: /^Skyblock/ }));
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(status()).toBe("Looking at the packs");
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Survival/ }));
  expect(boxes()).toEqual(["Fancy What Fancy draws", "Plain What Plain draws"]);
  expect(status()).toBe("");
  // Without a list the button says what is missing.
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Skyblock/ }));
  await press(button("Copy packs"));
  expect(problems()).toContain("Tick the packs that you want to copy.");
  // What was there before is not shown while the player waits.
  theirs.survival = new Promise(() => {}) as never;
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Survival/ }));
  expect(screen.queryByRole("checkbox")).toBeNull();
  // Why nobody can say what is there stands in the question.
  theirs.skyblock = { code: "storage", message: "The folder cannot be read." };
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Skyblock/ }));
  expect(problems()).toContain("The folder cannot be read.");
  // It is nothing about the next one.
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Survival/ }));
  expect(problems()).not.toContain("The folder");
  expect(status()).toBe("Looking at the packs");
  await press(button("Cancel"));
  expect(asked).toEqual([]);
});

test("a shader pack of another instance says what it may not work with", async () => {
  isShaderTab([]);
  const old = pack("Moon", { stage: "beta", otherVersion: { age: "tooOld", game: "1.7.10" } });
  others([["Survival", 3]], { survival: [pack("Mist", { description: "", otherVersion: { age: "older", game: "1.16.5" } }), old, pack("Odd", { fault: "unclear" })] });
  await open();
  await openCopy("Shader packs");
  expect(screen.getByRole("dialog", { name: "Copy shader packs from another instance" })).toBeTruthy();
  expect(screen.getByRole("dialog").textContent).toContain("the first in this list that you copy. All others go off.");
  expect(boxes()).toEqual(["Mist Made for 1.16.5. It may not work with 26.4.1.", "Moon Beta Too old · Made for 1.7.10. It may not work with 26.4.1.", "Odd The file is damaged, or another program uses it (off)"]);
  expect(kinds).toContain("packs_of_another shader");
});

test("an instance of which no pack can be copied says so, and offers no copy", async () => {
  others([["Survival", 1], ["Skyblock", 1]], { survival: [pack("Folder", { fault: "noZip" })], skyblock: [pack("Clouds")] });
  await open();
  await openCopy();
  expect(screen.getByRole("dialog").textContent).toContain("No pack of this instance can be copied.");
  expect(screen.queryByRole("button", { name: "Copy packs" })).toBeNull();
  await press(screen.getByRole("combobox", { name: "Copy from" }));
  await press(screen.getByRole("option", { name: /^Skyblock/ }));
  expect(button("Copy packs")).toBeTruthy();
});

test("where the game chooses the pack, nobody promises that a copy is turned on", async () => {
  others([["Survival", 1]], { survival: [pack("Plain")] });
  isOrdered = false;
  await open();
  await openCopy();
  expect(screen.getByRole("dialog").textContent).toContain("Choose a new one in the game, under Options.");
});

test("without packs in any other instance there is nothing to choose", async () => {
  others([["PvP", 3], ["Empty", 0]], {});
  await open();
  await openCopy();
  expect(screen.getByRole("dialog").textContent).toContain("No other instance has resource packs.");
  expect(screen.queryByRole("button", { name: "Copy packs" })).toBeNull();
  await press(button("Close"));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("while the game still draws with a shader pack, nobody says that it draws without", async () => {
  const none = () => screen.queryByText(/^No shader pack is on/);
  isShaderTab([pack("Mist", { waiting: "turnOff" }), pack("Fog", { isOn: false })]);
  await open();
  expect(none()).toBeNull();
  expect(screen.getByText(/^Iris uses one shader pack/)).toBeTruthy();
});

test("the question before a pack goes speaks of shaders only for the one in use", async () => {
  const inUse = async (list: () => void) => {
    list();
    const unmount = await open();
    await press(button("More for Mist"));
    await press(screen.getByRole("menuitem", { name: "Remove" }));
    const says = screen.getByRole("dialog").textContent.includes("It is the one in use.");
    unmount();
    return says;
  };
  expect(await inUse(() => isShaderTab([pack("Mist")]))).toBe(true);
  expect(await inUse(() => isShaderTab([pack("Mist", { isOn: false, waiting: "turnOn" })]))).toBe(false);
  expect(await inUse(() => ((packs = [pack("Mist")]), (kind = "resource"), (isOrdered = true)))).toBe(false);
});

test("the line about shaders counts the packs that the filter hides", async () => {
  isShaderTab([pack("Mist"), pack("Fog", { isOn: false })]);
  await open();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "fog" } });
  expect(names()).toEqual(["Fog"]);
  expect(screen.queryByText(/^No shader pack is on/)).toBeNull();
});
