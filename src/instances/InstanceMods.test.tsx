import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Begun, CoreError, Instance, InstanceMod, InstanceMods as Mods, ModRemoval, ModUpdates, ModVersion, Portable, RunningGame, Task, VersionDoubts } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { setLastApplied } from "../presets/lastApplied";
import { OPEN_TRAY } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";
import { InstanceMods } from "./InstanceMods";
import { forgetModUpdates, useModUpdates } from "./useModUpdates";

const NONE = /^No mods yet\./;

const busy: CoreError = { code: "network", message: "Modrinth is busy. Try again later." };

/** What the core answers, and what it was asked to begin. */
let mods: Mods | CoreError;
let updates: string[] | CoreError | (() => Promise<string[]>);
/** The mods whose file Modrinth does not know. */
let unknown: string[];
/** Those that were not there yet when Modrinth was asked. */
let late: string[];
/** Those whose newer build did not fit the others. */
let left: string[];
/** The mods after files of the player have joined the lockfile, once Modrinth has answered. */
let joined: Mods | undefined;
/** How long a look at the folder takes, in milliseconds. */
let slow: number;
/** How often Modrinth was asked because the player wanted that. */
let anew: number;
let begins: Begun;
let begun: unknown[];
/** The game, while it runs, and how often the tab said that mods are gone. */
let game: RunningGame | undefined;
let removals: number;
let removal: ModRemoval | CoreError;
/** The versions of a mod, and why one may not work. */
let versions: ModVersion[] | CoreError;
let doubts: VersionDoubts | CoreError | Promise<VersionDoubts>;
/** What the core says to a change of a mod. */
let changes: () => Promise<null>;
/** And when a mod may be updated again. */
let letting: () => null;
/** What it says when it opens something. */
let opening: () => null | Promise<null>;
let icons: ReturnType<typeof iconsInTests>;
/** The presets that there are. Only their number counts here. */
let presets: { id: string }[];
/** What of the mods goes into a preset. */
let portable: Portable | CoreError;

function fail(answer: unknown): never {
  throw answer;
}

const mod = (name: string, more: Partial<InstanceMod> = {}): InstanceMod => ({ file: `${name}.jar`, shownFile: more.file ?? `${name}.jar`, sha512: `hash of ${(more.file ?? `${name}.jar`).replace(/\.disabled$/, "")}`, name, project: name, isOn: true, base: (more.file ?? `${name}.jar`).replace(/\.disabled$/, ""), isPinned: false, waiting: null, description: `What ${name} does`, version: "1.0", says: { id: name.toLowerCase(), version: "1.0" }, isReplaced: false, ...more });
const version = (name: string, more: Partial<ModVersion> = {}): ModVersion => ({ id: `id of ${name}`, version: name, stage: "release", published: 1_798_000_000, isThere: false, ...more });
const task = (more: Partial<Task> = {}, project: string | null = null): Task => ({
  id: 7,
  title: "Fabric Performance: updating mods",
  instance: { id: "modded", work: "update", project },
  state: { type: "running" },
  stage: "Downloading",
  percent: 40,
  doneBytes: null,
  totalBytes: null,
  ended: null,
  ending: null,
  ...more,
});
const send = (more?: Partial<Task>, project?: string | null) => act(() => emit("core-event", { type: "task", data: task(more, project) }));

beforeEach(() => {
  mods = { mods: [mod("Fabric API"), mod("Jade"), mod("Sodium")], lastUpdate: null };
  updates = ["Fabric API", "Jade"];
  unknown = [];
  late = [];
  left = [];
  joined = undefined;
  slow = 0;
  anew = 0;
  begins = { type: "task", data: 7 };
  begun = [];
  game = undefined;
  removals = 0;
  removal = { libraries: [], unknown: [], neededBy: [] };
  versions = [version("3.0", { stage: "beta" }), version("2.0"), version("1.0", { isThere: true })];
  doubts = { problems: [], findings: [] };
  changes = () => Promise.resolve(null);
  letting = () => null;
  opening = () => null;
  icons = iconsInTests();
  presets = [];
  portable = { mods: ["Jade", "Sodium"], pinned: [], local: [], off: [], libraries: false, strays: [], packs: [] };
  window.location.hash = "#/instance/modded/mods";
  mockIPC(async (command, args) => {
    if (command === "tasks") return [];
    if (command === "presets") return { all: presets, unusable: [] };
    if (command === "icons") return icons.answer(args);
    if (command === "instance_mods") {
      if (slow > 0) await new Promise((done) => setTimeout(done, slow));
      return "code" in mods ? fail(mods) : mods;
    }
    if (command === "mod_updates") {
      const of = (newer: string[]): ModUpdates => {
        const isNew = joined !== undefined;
        mods = joined ?? mods;
        joined = undefined;
        if ((args as { anew: boolean }).anew) anew++;
        const all = "code" in mods ? [] : mods.mods;
        const files = (isWanted: (mod: InstanceMod) => boolean) => all.filter((mod) => mod.project && isWanted(mod)).map(({ sha512 }) => sha512);
        const known = files(({ name }) => ![...unknown, ...late].includes(name));
        return { newer, left, known, unknown: files(({ name }) => unknown.includes(name)), joined: isNew };
      };
      if (typeof updates === "function") return updates().then(of);
      return "code" in updates ? fail(updates) : of(updates);
    }
    if (command === "mods_for_preset") return "code" in portable ? fail(portable) : portable;
    if (command === "mod_removal") return "code" in removal ? fail(removal) : removal;
    if (command === "mod_versions") return "code" in versions ? fail(versions) : versions;
    if (command === "version_doubts") return "code" in doubts ? fail(doubts) : doubts;
    begun.push([command, args]);
    if (command === "change_mods") return changes();
    if (command === "save_as_preset") return Promise.resolve(opening()).then(() => ({ id: "shaders and more", name: "", builds: "release", entries: [] }));
    if (command === "let_mod_update") return letting();
    if (command === "open_mod_page" || command === "show_mods_folder") return opening();
    return begins;
  }, { shouldMockEvents: true });
});

const Tab = () => <InstanceMods id="modded" name="Fabric Performance" tasks={useTasks()} game={game} count={1} takesKeyboard={false} onRemoved={() => removals++} />;
const open = async () => {
  render(<Tab />);
  // The events are heard once the tasks were asked for.
  await act(() => new Promise((done) => setTimeout(done, 5)));
};
const button = (name: string) => screen.getByRole("button", { name });
const row = (name: string) => screen.getByRole("row", { name });
/** What stands under Status, and what below the name. */
const line = (name: string) => [...row(name).querySelectorAll(".mods-state")].map((one) => one.textContent).join(" · ");
const below = (name: string) => row(name).querySelector(".mods-line")?.textContent;
/** Opens the menu of a mod, or that of the list, and chooses from it. */
const choose = async (of: string, entry: string) => {
  await press(`More for ${of}`);
  await click(screen.getByRole(entry.startsWith("Show") ? "menuitemcheckbox" : "menuitem", { name: entry }));
};
const entries = async (of: string) => {
  await press(`More for ${of}`);
  const names = [...screen.getByRole("menu").querySelectorAll("button")].map((entry) => entry.textContent);
  await press(`More for ${of}`);
  return names;
};
const press = (name: string) =>
  act(async () => {
    button(name).focus();
    fireEvent.click(button(name));
    await Promise.resolve();
  });

/** What a screen reader hears about how it went. */
const said = () => screen.getAllByRole("status").map((news) => news.textContent).filter(Boolean);

test("the tab says which mods have an update", async () => {
  unknown = ["Strange"];
  mods = { mods: [mod("Fabric API"), mod("Jade", { isOn: false }), mod("mine.jar", { project: null, says: { id: "", version: "" } }), mod("Old", { isOn: false }), mod("Sodium"), mod("Strange")], lastUpdate: null };
  await open();
  expect(line("Strange")).toBe("Not known to Modrinth");
  expect(below("Strange")).toBe("What Strange does");
  expect(screen.getByText("Jade").title).toBe("Jade");
  expect(below("Sodium")).toBe("What Sodium does");
  expect(line("Fabric API")).toBe("Update available");
  expect(line("Jade")).toBe("Turned off · Update available");
  expect(line("mine.jar")).toBe("Added by hand");
  expect(line("Old")).toBe("Turned off");
  expect(line("Sodium")).toBe("Up to date");
  expect(screen.getByText("2 updates available.").parentElement!.textContent).toBe("2 updates available. Fabric API, Jade");
  expect(await entries("Jade")).toEqual(["Update this mod", "Details", "Choose another version", "Open its page on Modrinth", "Remove"]);
  expect(await entries("Sodium")).toEqual(["Details", "Choose another version", "Open its page on Modrinth", "Remove"]);
  // Modrinth has no page of these as far as anybody knows.
  for (const name of ["mine.jar", "Strange"]) expect(await entries(name)).toEqual(["Details", "Remove"]);
});

test("a file added by hand says what it is, until Modrinth knows it", async () => {
  const mine = mod("Mine", { project: null, description: "", version: "1.4.0", says: { id: "mine", version: "1.4.0" } });
  const lamps = mod("lamps.jar", { project: null, says: { id: "", version: "2" } });
  mods = { mods: [lamps, mine], lastUpdate: null };
  let answer: (updates: string[]) => void = () => {};
  updates = () => new Promise((done) => (answer = done));
  await open();
  expect(line("lamps.jar")).toBe("Added by hand");
  expect(line("Mine")).toBe("Added by hand");
  // What only its details say is not in the row.
  expect(below("Mine")).toBeUndefined();
  joined = { mods: [mod("Lamps", { file: "lamps.jar" }), mine], lastUpdate: null };
  await act(async () => {
    answer(["Lamps"]);
    await new Promise((done) => setTimeout(done, 5));
  });
  expect(line("Lamps")).toBe("Update available");
  expect(line("Mine")).toBe("Added by hand");
});

test("an update that is known before the files is not lost with the file from before", async () => {
  await open();
  expect(line("Sodium")).toBe("Up to date");
  // The player has put another build in its place, and the folder takes longer than Modrinth.
  mods = { mods: [mod("Sodium", { file: "older.jar" })], lastUpdate: null };
  updates = ["Sodium"];
  slow = 20;
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
    await new Promise((done) => setTimeout(done, 40));
  });
  expect(line("Sodium")).toBe("Update available");
});

test("the row that has the keyboard stays in view when a line comes above the mods", async () => {
  const seen: (string | null)[] = [];
  vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (this: Element) {
    seen.push(this.getAttribute("aria-label"));
  });
  await open();
  await press("Update all");
  await send();
  screen.getByRole("switch", { name: "Sodium" }).focus();
  seen.length = 0;
  await send({ state: { type: "finished" }, stage: "Updated: Jade", ended: 1, ending: 1 });
  await waitFor(() => expect(seen).toContain("Sodium"));
});

test("the cards hear what the tab has been told", async () => {
  forgetModUpdates();
  const instance = { id: "modded", name: "", game: { version: "26.4.1", type: "release" }, loader: { kind: "fabric", version: "0.20.1" }, mods: 3 } as Instance;
  const card = () => renderHook(() => useModUpdates([instance], [])).result;
  const first = card();
  await waitFor(() => expect(first.current.get("modded")).toBe(2));
  updates = ["Jade"];
  await open();
  // It opens with what is known by then.
  expect(card().current.get("modded")).toBe(1);
});

test("many names are cut short", async () => {
  const names = ["A", "B", "C", "D", "E"];
  mods = { mods: names.map((name) => mod(name)), lastUpdate: { names, isChosen: false, at: 1_798_000_000 } };
  updates = names;
  await open();
  expect(screen.getByText("5 updates available.").parentElement!.textContent).toContain("A, B, C and 2 more");
  screen.getByText(/^Updated on \d+ Dec 2026: A, B, C and 2 more\. The files from before are kept until the next update\.$/);
});

test("an applied preset is named as what the player can go back from", async () => {
  mods = { mods: [mod("Jade")], lastUpdate: { names: ["Jade"], isChosen: false, preset: "My mods", at: 1_798_000_000 } };
  await open();
  screen.getByText(/^My mods was applied on \d+ Dec 2026\. The files from before are kept until the next update\.$/);
  await press("Go back to the mods from before the preset");
  expect(begun).toEqual([["undo_update", { instance: "modded" }]]);
});

test("the tab says how the preset went that the player has just applied, once", async () => {
  setLastApplied({ task: 7, instance: "modded", preset: "mine" });
  await open();
  await send({ instance: { id: "modded", work: "apply", project: null }, state: { type: "finished" }, stage: "My mods is applied", ending: 1 });
  screen.getByText("My mods is applied");
  cleanup();
  await open();
  await send({ instance: { id: "modded", work: "apply", project: null }, state: { type: "finished" }, stage: "My mods is applied", ending: 1 });
  expect(screen.queryByText("My mods is applied")).toBeNull();
});

test("the More menu leads to the choice of a preset", async () => {
  await open();
  await choose("Mods", "Apply a preset");
  expect(window.location.hash).toBe("#/apply-to-instance/modded");
});

test("while a preset is applied, nothing says that all mods are updated", async () => {
  await open();
  await send({ instance: { id: "modded", work: "apply", project: null } });
  expect(button("Update all").getAttribute("aria-disabled")).toBe("true");
});

test("without updates nothing is offered", async () => {
  updates = [];
  await open();
  expect(line("Jade")).toBe("Up to date");
  expect(screen.queryByRole("button", { name: /Update/ })).toBeNull();
});

test("until somebody knows of updates, the mods are there already", async () => {
  let answer: (updates: string[]) => void = () => {};
  updates = () => new Promise((done) => (answer = done));
  await open();
  expect(line("Jade")).toBe("Looking for updates");
  await act(() => Promise.resolve(answer(["Jade"])));
  expect(line("Jade")).toBe("Update available");
});

test("without an answer about updates the mods stay, and the player can ask again", async () => {
  updates = busy;
  await open();
  screen.getByText(busy.message);
  expect(line("Jade")).toBe("Installed");
  updates = ["Jade"];
  await press("Try again");
  await waitFor(() => expect(line("Jade")).toBe("Update available"));
  expect(screen.queryByText(busy.message)).toBeNull();
  // The button is gone, and the keyboard is where it was.
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
});

test("one mod is updated from its menu, and its row says how far that is", async () => {
  await open();
  await choose("Jade", "Update this mod");
  expect(begun).toEqual([["update_mods", { instance: "modded", project: "Jade" }]]);
  await send({}, "Jade");
  expect(line("Jade")).toBe("Updating 40%");
  // The others wait for it.
  expect(button("Update all").getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(button("Update all"));
  expect(await entries("Fabric API")).toEqual(["Details", "Open its page on Modrinth", "Remove"]);
  expect(begun).toHaveLength(1);

  mods = { mods: [mod("Fabric API"), mod("Jade", { file: "jade-2.jar" }), mod("Sodium")], lastUpdate: { names: ["Jade"], isChosen: false, at: 1_798_000_000 } };
  // What is known of the others stays while the core asks again.
  updates = () => new Promise(() => {});
  await send({ state: { type: "finished" }, stage: "Updated: Jade", ended: 1, ending: 1 }, "Jade");
  // Nobody has asked about its new file yet.
  await waitFor(() => expect(line("Jade")).toBe("Looking for updates"));
  expect(line("Fabric API")).toBe("Update available");
  expect(said()).toEqual(["Updated: Jade"]);
  expect(document.activeElement).toBe(button("More for Fabric API"));
});

test("what came of an update that changed nothing does not hide when the last one was", async () => {
  mods = { mods: [mod("Fabric API"), mod("Jade")], lastUpdate: { names: ["Jade"], isChosen: false, at: 1_798_000_000 } };
  await open();
  await press("Update all");
  await send();
  await send({ state: { type: "finished" }, stage: "Nothing was newer", ended: 1, ending: 1 });
  await waitFor(() => expect(said()).toEqual(["Nothing was newer"]));
  screen.getByText(/^Updated on .*: Jade\./);
});

test("all are updated with one press, and one press goes back", async () => {
  await open();
  await press("Update all");
  expect(begun).toEqual([["update_mods", { instance: "modded", project: null }]]);
  await send();
  let opened = 0;
  window.addEventListener(OPEN_TRAY, () => opened++, { once: true });
  fireEvent.click(button("Updating 40%: Mods. Open tasks"));
  expect(opened).toBe(1);
  expect(await entries("Jade")).not.toContain("Update this mod");
  mods = { mods: [mod("Fabric API", { file: "api-2.jar" }), mod("Jade", { file: "jade-2.jar" })], lastUpdate: { names: ["Fabric API", "Jade"], isChosen: false, at: 1_798_000_000 } };
  updates = ["Fabric API"];
  await send({ state: { type: "finished" }, stage: "Updated: Fabric API, Jade", ended: 1, ending: 1 });

  begins = { type: "task", data: 8 };
  const goBack = await screen.findByText("Go back");
  // One line says it, with the button beside it.
  expect(goBack.closest(".instance-mods-last")!.textContent).toBe("Updated: Fabric API, JadeGo back");
  await screen.findByText("1 update available.");
  await press("Go back to the mods from before the update");
  expect(begun[1]).toEqual(["undo_update", { instance: "modded" }]);
  const undoing = { id: "modded", work: "undo" as const, project: null };
  await send({ id: 8, instance: undoing, percent: null });
  // The button that was pressed says so, and the others wait.
  expect(button("Going back: Mods. Open tasks").textContent).toBe("Going back");
  expect(button("Update all").textContent).toBe("Update all");
  expect(button("Update all").getAttribute("aria-disabled")).toBe("true");
  mods = { mods: [mod("Jade")], lastUpdate: null };
  await send({ id: 8, instance: undoing, state: { type: "finished" }, stage: "The mods are as before the update", ended: 2, ending: 2 });
  await waitFor(() => expect(screen.queryByText("Go back")).toBeNull());
  expect(said()).toEqual(["The mods are as before the update"]);
  // It stands above the mods, where the button was.
  const rows = document.querySelector(".rows")!;
  expect(rows.compareDocumentPosition(screen.getByText("The mods are as before the update"))).toBe(Node.DOCUMENT_POSITION_PRECEDING);
});

test("why an update did not come is said", async () => {
  await open();
  begins = { type: "inTheWay", data: "game" };
  await press("Update all");
  screen.getByText("The game of this instance is running. Stop it first, then try again.");
  begins = { type: "task", data: 7 };
  await press("Update all");
  await send({ state: { type: "failed", error: { code: "network", message: "No answer. Nothing was changed." } }, ended: 1, ending: 1 });
  const alerts = screen.getAllByRole("alert").filter((alert) => alert.textContent);
  expect(alerts.map((alert) => alert.textContent)).toEqual(["No answer. Nothing was changed."]);
  expect(said()).toEqual([]);
  expect(button("Update all").getAttribute("aria-disabled")).toBe("false");
});

test("while the folder is read, nobody says that a tab with mods has none", async () => {
  render(<Tab />);
  expect(screen.queryByText(NONE)).toBeNull();
  screen.getByRole("link", { name: "Add mods" });
  await waitFor(() => expect(screen.queryAllByRole("row").length).toBeGreaterThan(1));
});

test("a folder that cannot be read says why, and can be tried again", async () => {
  mods = { code: "storage", message: "The folder cannot be read." };
  updates = mods;
  await open();
  const alerts = screen.getAllByRole("alert").filter((alert) => alert.textContent);
  expect(alerts).toHaveLength(1);
  within(alerts[0]!).getByText("The folder cannot be read.");
  // It has a mod all the same.
  expect(screen.queryByText(NONE)).toBeNull();
  screen.getByRole("link", { name: "Add mods" });
  mods = { mods: [mod("Jade")], lastUpdate: null };
  updates = [];
  await press("Try again");
  await waitFor(() => expect(line("Jade")).toBe("Up to date"));
});

const click = (what: Element) =>
  act(async () => {
    fireEvent.click(what);
    await Promise.resolve();
  });
const toggle = (name: string) => screen.getByRole("switch", { name });
const isOn = (name: string) => toggle(name).getAttribute("aria-checked") === "true";
const menu = async (name: string) => {
  await press(`More for ${name}`);
  await click(screen.getByRole("menuitem", { name: "Remove" }));
  return within(screen.getByRole("dialog", { name: `Remove ${name}?` }));
};
const runs: RunningGame = { instance: "modded", name: "Fabric Performance", colour: "violet", since: 1_798_000_000, stopping: false };

test("a switch turns a mod off and on, and shows it at once", async () => {
  await open();
  let answer: () => void = () => {};
  changes = () => new Promise((done) => (answer = () => done(null)));
  toggle("Jade").focus();
  fireEvent.click(toggle("Jade"));
  expect(begun).toEqual([["change_mods", { instance: "modded", files: ["Jade.jar"], change: "turnOff" }]]);
  expect([isOn("Jade"), isOn("Sodium")]).toEqual([false, true]);
  // A second press waits for the first one. Another mod does not.
  fireEvent.click(toggle("Jade"));
  expect(begun).toHaveLength(1);
  expect(toggle("Sodium").getAttribute("aria-disabled")).toBeNull();

  mods = { mods: [mod("Fabric API"), mod("Jade", { file: "Jade.jar.disabled", isOn: false }), mod("Sodium")], lastUpdate: null };
  await act(() => Promise.resolve(answer()));
  // What is known about its update stays, and the switch keeps the keyboard.
  expect(line("Jade")).toBe("Turned off · Update available");
  expect(document.activeElement).toBe(toggle("Jade"));
  changes = () => Promise.resolve(null);
  await click(toggle("Jade"));
  expect(begun[1]).toEqual(["change_mods", { instance: "modded", files: ["Jade.jar.disabled"], change: "turnOn" }]);
});

test("a switch goes back when the mod stays as it was, and says why", async () => {
  await open();
  changes = () => fail({ code: "storage", message: "The name is taken." });
  await click(toggle("Jade"));
  screen.getByText("The name is taken.");
  expect(isOn("Jade")).toBe(true);
  changes = () => Promise.resolve(null);
  await click(toggle("Jade"));
  expect(screen.queryByText("The name is taken.")).toBeNull();
});

test("the list is filtered by the names of the mods", async () => {
  mods = { mods: [mod("Fabric API"), mod("Jade", { description: "Like fabric" }), mod("Sodium")], lastUpdate: null };
  await open();
  const field = screen.getByRole<HTMLInputElement>("searchbox", { name: "Filter installed mods" });
  const names = () => screen.queryAllByRole("rowheader").map((one) => one.closest("tr")!.getAttribute("aria-label"));
  fireEvent.change(field, { target: { value: " FABRIC " } });
  expect(names()).toEqual(["Fabric API"]);
  // What there is to update does not depend on it.
  screen.getByText("2 updates available.");
  fireEvent.change(field, { target: { value: "nothing" } });
  expect(names()).toEqual([]);
  screen.getByText("No mod here has that in its name.");
  await press("Show all mods");
  expect(names()).toEqual(["Fabric API", "Jade", "Sodium"]);
  expect(document.activeElement).toBe(field);
});

test("versions and sources are shown when the player wants them", async () => {
  unknown = ["Strange"];
  mods = { mods: [mod("Jade", { stage: "beta" }), mod("mine.jar", { project: null, version: "" }), mod("Strange")], lastUpdate: null };
  await open();
  const cells = (name: string) => [...row(name).querySelectorAll(".mods-wide")].map((cell) => [...cell.querySelectorAll("code")].map((one) => one.textContent).join(" ") || cell.textContent);
  expect(cells("Jade")).toEqual([]);
  expect(within(row("Jade")).getByText("Beta")).toBeDefined();
  await choose("Mods", "Show versions and sources");
  expect(cells("Jade")).toEqual(["1.0 Jade.jar", "Modrinth"]);
  expect(cells("mine.jar")).toEqual(["mine.jar.jar", "Added by hand"]);
  expect(cells("Strange")).toEqual(["1.0 Strange.jar", "Not known to Modrinth"]);
  await choose("Mods", "Show versions and sources");
  expect(cells("Jade")).toEqual([]);
});

test("nobody is said to be the source before Modrinth has answered", async () => {
  updates = busy;
  await open();
  await choose("Jade", "Details");
  expect(details("Jade").queryByText("Modrinth")).toBeNull();
  details("Jade").getByText("Not checked yet");
  await press("Close");
  await choose("Mods", "Show versions and sources");
  expect(row("Jade").querySelector("td.mods-wide.mods-quiet")!.textContent).toBe("Not checked yet");
  expect(await entries("Jade")).toEqual(["Details", "Remove"]);
});

const details = (name: string) => within(screen.getByRole("dialog", { name }));

test("of a file that is not what the lockfile says, the details say what the file says", async () => {
  unknown = ["Strange"];
  mods = { mods: [mod("Strange", { why: { type: "player" }, version: "9.9", says: { id: "evil", version: "6.6" } })], lastUpdate: null };
  await open();
  await choose("Mods", "Show versions and sources");
  expect(row("Strange").querySelector(".mods-version")!.textContent).toBe("6.6Strange.jar");
  await choose("Strange", "Details");
  for (const said of ["Modrinth does not know this file as Strange", "evil", "6.6"]) details("Strange").getByText(said);
  for (const not of ["Modrinth", "9.9", "You added it"]) expect(details("Strange").queryByText(not)).toBeNull();
});

test("a strange file is not taken for the real one that is there too", async () => {
  unknown = ["Fake"];
  mods = { mods: [mod("Jade"), mod("Fake", { project: "Jade", isOn: false })], lastUpdate: null };
  await open();
  expect(line("Jade")).toBe("Update available");
  // It says so also while it is off, and nobody offers to update it.
  expect(line("Fake")).toBe("Turned off · Not known to Modrinth");
  expect(await entries("Fake")).toEqual(["Details", "Remove"]);
  screen.getByText("1 update available.");
});

test("a mod that came after the question is not said to be from Modrinth", async () => {
  late = ["Jade"];
  await open();
  expect(line("Jade")).toBe("Update available");
  await choose("Mods", "Show versions and sources");
  expect(row("Jade").querySelector("td.mods-wide.mods-quiet")!.textContent).toBe("Not checked yet");
  expect(await entries("Jade")).not.toContain("Open its page on Modrinth");
});

test("the details of a mod say what it is and why it is there", async () => {
  mods = { mods: [mod("Jade", { why: { type: "player" } }), mod("Glass", { why: { type: "needed", data: "Jade" } })], lastUpdate: null };
  await open();
  expect([below("Jade"), below("Glass")]).toEqual(["What Jade does", "Added because Jade needs it"]);
  await choose("Glass", "Details");
  for (const said of ["What Glass does", "Glass.jar", "Modrinth", "Jade needs it", "glass"]) details("Glass").getByText(said);
  expect(details("Glass").getByRole("button", { name: "Copy: File" })).toBeDefined();
  await press("Close");
  expect(screen.queryByRole("dialog")).toBeNull();
  await choose("Jade", "Details");
  screen.getByText("You added it");
});

test("the player can have Modrinth asked now, and hears that there is nothing", async () => {
  await open();
  expect(anew).toBe(0);
  let answer: (updates: string[]) => void = () => {};
  updates = () => new Promise((done) => (answer = done));
  await choose("Mods", "Check for updates now");
  expect(line("Jade")).toBe("Looking for updates");
  await act(async () => {
    answer([]);
    await new Promise((done) => setTimeout(done, 5));
  });
  expect(anew).toBe(1);
  expect(line("Jade")).toBe("Up to date");
  expect(said()).toEqual(["No newer versions found."]);
  // Coming back to the window is no such question.
  updates = [];
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
    await new Promise((done) => setTimeout(done, 5));
  });
  expect(anew).toBe(1);
  expect(said()).toEqual([]);
});

test("the answer to the question for updates is not hidden by what was said before", async () => {
  await open();
  const dialog = await menu("Jade");
  mods = { mods: [mod("Fabric API"), mod("Sodium")], lastUpdate: null };
  updates = [];
  await click(dialog.getByRole("button", { name: "Remove" }));
  expect(said()).toEqual(["Removed: Jade"]);
  await choose("Mods", "Check for updates now");
  await waitFor(() => expect(said()).toEqual(["No newer versions found."]));
});

test("an update that goes on says how it went, also when the player has checked meanwhile", async () => {
  await open();
  await choose("Jade", "Update this mod");
  await send({}, "Jade");
  await choose("Mods", "Check for updates now");
  await send({ state: { type: "finished" }, stage: "Updated: Jade", ended: 1, ending: 1 }, "Jade");
  await waitFor(() => expect(said()).toEqual(["Updated: Jade"]));
});

test("the list has the keyboard when its last mod is gone", async () => {
  mods = { mods: [mod("Jade")], lastUpdate: null };
  await open();
  const dialog = await menu("Jade");
  mods = { mods: [], lastUpdate: null };
  await click(dialog.getByRole("button", { name: "Remove" }));
  await screen.findByText(NONE);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
});

test("nothing newer is said only when there is nothing newer", async () => {
  [updates, left] = [["Jade"], ["Jade"]];
  await open();
  await choose("Mods", "Check for updates now");
  await waitFor(() => expect(said()).toEqual(["No newer versions found that fit the other mods here."]));
  expect(line("Jade")).toBe("Update available");
});

test("the filter gets the keyboard when the only mod that it shows is gone", async () => {
  await open();
  const field = screen.getByRole("searchbox");
  fireEvent.change(field, { target: { value: "jade" } });
  const dialog = await menu("Jade");
  mods = { mods: [mod("Fabric API"), mod("Sodium")], lastUpdate: null };
  await click(dialog.getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(screen.queryByRole("row", { name: "Jade" })).toBeNull());
  expect(document.activeElement).toBe(field);
});

test("the page of a mod and the folder of the mods open, or say why not", async () => {
  await open();
  await choose("Jade", "Open its page on Modrinth");
  await choose("Mods", "Open the mods folder");
  expect(begun).toEqual([["open_mod_page", { project: "Jade" }], ["show_mods_folder", { instance: "modded" }]]);
  opening = () => fail({ code: "unavailable", message: "The folder could not be opened. Try again." });
  await choose("Mods", "Open the mods folder");
  await screen.findByText("The folder could not be opened. Try again.");
});

test("an update that did not fit the others is not offered with them again", async () => {
  left = ["Jade"];
  await open();
  screen.getByText("1 update available.");
  expect(below("Jade")).toBe("Its newer version does not fit the other mods here");
  expect(line("Jade")).toBe("Update available");
  // The player can try once more.
  expect(await entries("Jade")).toContain("Update this mod");
});

test("without mods the folder can still be opened", async () => {
  mods = { mods: [], lastUpdate: null };
  await open();
  screen.getByText(NONE);
  expect(screen.queryByRole("searchbox")).toBeNull();
  // There is no preset yet either.
  expect(screen.queryByRole("link", { name: "Apply a preset" })).toBeNull();
  expect(await entries("Mods")).toEqual(["Apply a preset", "Open the mods folder"]);
});

test("an instance without mods can get a preset, and says when it is on its way", async () => {
  mods = { mods: [], lastUpdate: null };
  presets = [{ id: "mine" }];
  await open();
  expect((await screen.findByRole("link", { name: "Apply a preset" })).getAttribute("href")).toBe("#/apply-to-instance/modded");
  await send({ instance: { id: "modded", work: "apply", project: null }, title: "Fabric Performance: applying Lights" });
  expect(screen.queryByText(NONE)).toBeNull();
  screen.getByText("The preset is on its way.");
});

test("the switches wait for work with the mods and for a start of the game", async () => {
  await open();
  for (const work of ["mods", "update", "undo", "apply", "launch"] as const) {
    await send({ instance: { id: "modded", work, project: null } });
    expect(toggle("Jade").getAttribute("aria-disabled"), work).toBe("true");
    expect(toggle("Jade").title).toBe(work === "launch" ? "This waits until the game has started." : "This waits until the other work with the mods has ended.");
    fireEvent.click(toggle("Jade"));
  }
  for (const instance of [{ id: "modded", work: "verify" as const, project: null }, { id: "other", work: "mods" as const, project: null }]) {
    await send({ instance });
    expect(toggle("Jade").getAttribute("aria-disabled")).toBeNull();
  }
  expect(begun).toEqual([]);
});

test("what waits for the end of the game is said in the row, and the player can take it back", async () => {
  game = runs;
  const waits = [
    mod("Off", { waiting: "turnOff" }),
    mod("On", { file: "On.jar.disabled", isOn: false, waiting: "turnOn" }),
    mod("Gone", { waiting: "remove" }),
  ];
  mods = { mods: waits, lastUpdate: null };
  updates = ["Off", "Gone"];
  await open();
  expect(line("Off")).toBe("Turned off once the game has ended · Update available");
  expect(line("On")).toBe("Turned on once the game has ended");
  expect(line("Gone")).toBe("Removed once the game has ended");
  expect([isOn("Off"), isOn("On")]).toEqual([false, true]);
  expect(screen.queryByRole("switch", { name: "Gone" })).toBeNull();
  expect(screen.queryByRole("button", { name: "More for Gone" })).toBeNull();

  changes = () => {
    mods = { mods: [mod("Gone")], lastUpdate: null };
    return Promise.resolve(null);
  };
  await press("Keep Gone");
  expect(begun).toEqual([["change_mods", { instance: "modded", files: ["Gone.jar"], change: "keep" }]]);
  expect(isOn("Gone")).toBe(true);
  expect(document.activeElement).toBe(row("Gone"));
});

test("without a game what waits is done at the next start", async () => {
  const waits = [mod("Off", { waiting: "turnOff" }), mod("On", { isOn: false, waiting: "turnOn" }), mod("Gone", { waiting: "remove" })];
  mods = { mods: waits, lastUpdate: null };
  updates = [];
  await open();
  expect(line("Off")).toBe("Turned off when you play next");
  expect(line("On")).toBe("Turned on when you play next");
  expect(line("Gone")).toBe("Removed when you play next");
});

test("the mods are looked at again when the game has ended", async () => {
  game = runs;
  mods = { mods: [mod("Jade", { waiting: "turnOff" })], lastUpdate: null };
  updates = [];
  const { rerender } = render(<Tab />);
  await waitFor(() => expect(line("Jade")).toBe("Turned off once the game has ended"));
  game = undefined;
  mods = { mods: [mod("Jade", { file: "Jade.jar.disabled", isOn: false })], lastUpdate: null };
  rerender(<Tab />);
  await waitFor(() => expect(line("Jade")).toBe("Turned off"));
});

test("Remove offers what nothing else needs, and the next row gets the keyboard", async () => {
  removal = { libraries: [{ file: "glass.jar", name: "Glass" }, { file: "wax.jar", name: "Wax" }], unknown: [], neededBy: [] };
  await open();
  const dialog = await menu("Jade");
  dialog.getByText("Its file goes to the recycle bin. You can get it back from there.");
  expect(dialog.getByRole<HTMLInputElement>("checkbox", { name: "Also remove what nothing else needs: Glass, Wax" }).checked).toBe(true);
  mods = { mods: [mod("Fabric API"), mod("Sodium")], lastUpdate: null };
  await click(dialog.getByRole("button", { name: "Remove" }));
  expect(begun).toEqual([["change_mods", { instance: "modded", files: ["Jade.jar", "glass.jar", "wax.jar"], change: "remove" }]]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(said()).toEqual(["Removed: Jade, Glass, Wax"]);
  expect(removals).toBe(1);
  expect(document.activeElement).toBe(row("Sodium"));
  // It would take the switch away from under the pointer.
  await click(screen.getByRole("switch", { name: "Sodium" }));
  expect(said()).toEqual(["Removed: Jade, Glass, Wax"]);
});

test("the libraries stay when the player says so, and when nobody knows what else needs them", async () => {
  removal = { libraries: [{ file: "glass.jar", name: "Glass" }], unknown: ["mine.jar"], neededBy: [] };
  await open();
  const dialog = await menu("Jade");
  dialog.getByText("MC Launcher cannot tell what these other mods need: mine.jar.");
  const box = dialog.getByRole<HTMLInputElement>("checkbox");
  // It came after the question, which had the keyboard on Cancel.
  expect(document.activeElement).toBe(box);
  // Enter in that moment removes nothing.
  expect(fireEvent.keyDown(box, { key: "Enter" })).toBe(false);
  expect(box.getAttribute("aria-describedby")).toBe(dialog.getByText(/cannot tell/).id);
  expect(box.checked).toBe(false);
  fireEvent.click(box);
  expect(box.checked).toBe(true);
  fireEvent.click(box);
  await click(dialog.getByRole("button", { name: "Remove" }));
  expect(begun).toEqual([["change_mods", { instance: "modded", files: ["Jade.jar"], change: "remove" }]]);
});

test("the question names the mods that need it", async () => {
  await open();
  for (const [neededBy, words] of [
    [["Iris"], "Iris needs it and will not work without it."],
    [["A", "B", "C", "D", "E"], "A, B, C and 2 more need it and will not work without it."],
  ] as const) {
    removal = { libraries: [], unknown: [], neededBy: [...neededBy] };
    const dialog = await menu("Jade");
    expect(dialog.getByText(words).getAttribute("role")).toBe("status");
    fireEvent.click(dialog.getByRole("button", { name: "Cancel" }));
  }
});

test("without libraries, or without an answer about them, only the mod goes", async () => {
  await open();
  for (const answer of [{ libraries: [], unknown: ["mine.jar"], neededBy: [] }, busy]) {
    removal = answer;
    const dialog = await menu("Jade");
    expect(dialog.queryByRole("checkbox")).toBeNull();
    expect(dialog.queryAllByText("MC Launcher cannot tell now which mods need it, and which libraries only it needs. The libraries stay.").length).toBe(answer === busy ? 1 : 0);
    expect(dialog.queryByText(/other mods/)).toBeNull();
    fireEvent.click(dialog.getByRole("button", { name: "Cancel" }));
  }
  expect(begun).toEqual([]);
});

test("a mod that cannot go stays, and the question says why", async () => {
  await open();
  const dialog = await menu("Jade");
  changes = () => fail({ code: "storage", message: "Close the program that uses it." });
  await click(dialog.getByRole("button", { name: "Remove" }));
  dialog.getByText("Close the program that uses it.");
  // Some of them may have gone.
  expect(removals).toBe(1);
});

test("while the game runs a mod goes later, and its row says so", async () => {
  game = runs;
  await open();
  const dialog = await menu("Jade");
  dialog.getByText("Its file goes to the recycle bin once the game has ended.");
  mods = { mods: [mod("Fabric API"), mod("Jade", { waiting: "remove" }), mod("Sodium")], lastUpdate: null };
  await click(dialog.getByRole("button", { name: "Remove" }));
  expect(line("Jade")).toBe("Removed once the game has ended");
  expect(said()).toEqual([]);
  expect(document.activeElement).toBe(row("Jade"));
});

test("a mod that is there twice has two rows", async () => {
  mods = { mods: [mod("Jade"), mod("Jade", { file: "Jade.jar.disabled", isOn: false })], lastUpdate: null };
  await open();
  expect(screen.getAllByRole("switch", { name: "Jade" }).map((one) => one.getAttribute("aria-checked"))).toEqual(["true", "false"]);
});

test("a mod has the icon of its project, and a file that Modrinth does not know its own", async () => {
  mods = { mods: [mod("Jade"), mod("Lamps", { project: null }), mod("Sodium")], lastUpdate: null };
  updates = [];
  unknown = ["Sodium"];
  await open();
  const file = (name: string) => ({ type: "file", data: { instance: "modded", file: `${name}.jar` } });
  await waitFor(() => expect(icons.asked).toContainEqual(file("Sodium")));
  expect(icons.asked).toContainEqual({ type: "project", data: "Jade" });
  expect(icons.asked).toContainEqual(file("Lamps"));
  expect(icons.asked).not.toContainEqual(file("Jade"));
});

/** The rows of the list of versions, and the one that is chosen. */
const listed = () => screen.getAllByRole<HTMLInputElement>("radio").map((radio) => `${radio.checked ? "* " : ""}${radio.closest("label")!.textContent.replace(/\s+/g, " ")}`);
const settle = () => act(() => new Promise((done) => setTimeout(done, 5)));
const pick = (name: RegExp) => fireEvent.click(screen.getByRole("radio", { name }));
const pressed = async (name: string) => {
  await press(name);
  await settle();
};

test("another version takes the place of a mod, and the row says that it stays", async () => {
  updates = [];
  await open();
  await choose("Jade", "Choose another version");
  const dialog = screen.getByRole("dialog", { name: "Choose a version of Jade" });
  await settle();
  const day = /(\d+ \w+ 2026)/.exec(listed()[0]!)![1];
  expect(listed()).toEqual([`3.0 Beta ${day}`, `2.0 ${day}`, `* 1.0 Installed ${day}`]);
  // The keyboard is on the one that is there.
  expect(document.activeElement).toBe(screen.getAllByRole("radio")[2]);
  within(dialog).getByText("The mod stays on the version you choose until you let it be updated again.");
  expect(within(dialog).getByRole("button", { name: "Stay on this version" })).toBeTruthy();

  pick(/^2\.0/);
  await pressed("Use this version");
  expect(begun).toEqual([["choose_version", { instance: "modded", project: "Jade", version: "id of 2.0", despite: false }]]);
  expect(screen.queryByRole("dialog")).toBeNull();
  await send({}, "Jade");
  expect(line("Jade")).toBe("Updating 40%");

  mods = { mods: [mod("Fabric API"), mod("Jade", { file: "jade-2.jar", isPinned: true }), mod("Sodium")], lastUpdate: { names: ["Jade"], isChosen: true, at: 1_798_000_000 } };
  await send({ state: { type: "finished" }, stage: "Jade 2.0 is there", ended: 1, ending: 1 }, "Jade");
  await settle();
  expect(line("Jade")).toBe("Not updated");
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
  expect(below("Jade")).toBe("Stays on the version that you chose");
  expect(said()).toContain("Jade 2.0 is there");
  expect(document.querySelector(".instance-mods-last")!.textContent).toBe("Jade 2.0 is thereGo back");
  expect(await entries("Jade")).toEqual(["Let it be updated again", "Details", "Choose another version", "Open its page on Modrinth", "Remove"]);
});

test("what was said about something else does not stand beside Go back", async () => {
  mods = { mods: [mod("Jade")], lastUpdate: { names: ["Jade"], isChosen: true, at: 1_798_000_000 } };
  updates = [];
  await open();
  await choose("Mods", "Check for updates now");
  await settle();
  const [news, last] = document.querySelectorAll(".instance-mods-last > p");
  expect(news!.textContent).toBe("No newer versions found.");
  expect(last!.textContent).toMatch(/^Changed on \d+ Dec 2026: Jade\. The files from before are kept until the next update\.$/);
});

test("one entry lets a mod be updated again, and the updates are looked at anew", async () => {
  updates = [];
  mods = { mods: [mod("Jade", { isPinned: true })], lastUpdate: null };
  await open();
  mods = { mods: [mod("Jade")], lastUpdate: null };
  updates = ["Jade"];
  await choose("Jade", "Let it be updated again");
  await settle();
  expect(begun).toEqual([["let_mod_update", { instance: "modded", project: "Jade" }]]);
  expect(line("Jade")).toBe("Update available");
  expect(below("Jade")).toBe("What Jade does");
});

test("what the change to another version said is gone when the mod may be updated again", async () => {
  updates = [];
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  pick(/^2\.0/);
  await pressed("Use this version");
  mods = { mods: [mod("Jade", { isPinned: true })], lastUpdate: null };
  await send({ state: { type: "finished" }, stage: "Jade 2.0 is there. It stays on this version.", ended: 1, ending: 1 }, "Jade");
  await settle();
  expect(said()).toEqual(["Jade 2.0 is there. It stays on this version."]);

  mods = { mods: [mod("Jade")], lastUpdate: null };
  await choose("Jade", "Let it be updated again");
  await settle();
  expect(said()).toEqual([]);
});

test("nobody says that there is nothing newer of a mod that stays", async () => {
  updates = [];
  mods = { mods: [mod("Jade", { isPinned: true })], lastUpdate: null };
  await open();
  await choose("Mods", "Check for updates now");
  await settle();
  expect(said()).toEqual(["No newer versions found. A mod that stays on a chosen version is not looked at."]);
});

test("why a version may not work is said before it comes, and the player can take another one", async () => {
  doubts = {
    problems: [{ type: "incompatible", data: { one: { project: "jade", name: "Jade" }, other: { project: "sodium", name: "Sodium" } } }],
    findings: [{ problem: "otherBuild", stopsTheGame: true, other: "Jade", needs: [], mods: [{ file: "Sodium.jar", name: "Sodium", version: "1" }], isEither: false, off: null, project: null }],
  };
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  pick(/^3\.0/);
  await pressed("Use this version");
  const question = screen.getByRole("dialog", { name: "Use Jade 3.0 all the same?" });
  within(question).getByText("Jade and Sodium do not work together. The game may not start with both.");
  within(question).getByText("Sodium needs another version of Jade.");
  expect(begun).toEqual([]);

  await pressed("Choose another version");
  // What the player had chosen is still chosen.
  expect(listed()[0]).toMatch(/^\* 3\.0/);
  await pressed("Use this version");
  begins = { type: "inTheWay", data: "game" };
  await pressed("Use it anyway");
  within(screen.getByRole("dialog")).getByText("The game of this instance is running. Stop it first, then try again.");
  begins = { type: "task", data: 7 };
  await pressed("Use it anyway");
  expect(begun.at(-1)).toEqual(["choose_version", { instance: "modded", project: "Jade", version: "id of 3.0", despite: true }]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("whoever leaves while a version is checked gets no other version", async () => {
  let answer: (doubts: VersionDoubts) => void = () => {};
  doubts = new Promise((done) => (answer = done));
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  pick(/^2\.0/);
  await pressed("Use this version");
  within(screen.getByRole("dialog")).getByText("Checking whether it fits your other mods");
  await press("Cancel");
  expect(screen.queryByRole("dialog")).toBeNull();
  // The files that are on their way are not waited for either.
  expect(begun).toEqual([["stop_version_doubts", {}]]);
  answer({ problems: [], findings: [] });
  await settle();
  expect(begun).toHaveLength(1);
});

test("the version that is there can stay, and nothing happens when it does already", async () => {
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  await pressed("Stay on this version");
  expect(begun).toEqual([["choose_version", { instance: "modded", project: "Jade", version: "id of 1.0", despite: false }]]);

  cleanup();
  begun = [];
  mods = { mods: [mod("Jade", { isPinned: true })], lastUpdate: null };
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  await pressed("Stay on this version");
  expect(begun).toEqual([]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("without the versions the dialog says why, and asks again", async () => {
  const known = versions;
  versions = busy;
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  within(screen.getByRole("dialog")).getByText("Modrinth is busy. Try again later.");
  // One that is for another version of the game is not in the list. The newest finished one is the choice then.
  versions = (known as ModVersion[]).slice(0, 2);
  await press("Try again");
  expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true);
  await settle();
  expect(listed()[1]).toMatch(/^\* 2\.0/);
  expect(document.activeElement).toBe(screen.getAllByRole("radio")[1]);

  cleanup();
  versions = busy;
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  versions = [];
  await pressed("Try again");
  expect(document.activeElement).toBe(button("Close"));
  expect(screen.queryByText(/^The mod stays on the version you choose/)).toBeNull();
  within(screen.getByRole("dialog")).getByText("Modrinth has no version of this mod for this instance.");
  expect(screen.queryByRole("button", { name: "Use this version" })).toBeNull();
});

test("a version that cannot be checked does not come", async () => {
  doubts = busy;
  await open();
  await choose("Jade", "Choose another version");
  await settle();
  pick(/^2\.0/);
  await pressed("Use this version");
  within(screen.getByRole("dialog")).getByText("Modrinth is busy. Try again later.");
  expect(begun).toEqual([]);
});

test("why a mod cannot be updated again now is said", async () => {
  mods = { mods: [mod("Jade", { isPinned: true })], lastUpdate: null };
  letting = () => fail({ code: "instanceBusy", message: "Something else goes on with this instance." });
  await open();
  await choose("Jade", "Let it be updated again");
  await settle();
  screen.getByText("Something else goes on with this instance.");
  expect(below("Jade")).toBe("Stays on the version that you chose");
});

test("of a file that Modrinth does not know nobody says that it stays", async () => {
  mods = { mods: [mod("Strange", { isPinned: true })], lastUpdate: null };
  unknown = ["Strange"];
  await open();
  expect(line("Strange")).toBe("Not known to Modrinth");
  expect(below("Strange")).toBe("What Strange does");
  expect(await entries("Strange")).toEqual(["Details", "Remove"]);
});

test("a mod with another file is not the one that had an update, also when a second file of it is there", async () => {
  const second = mod("Old Jade", { project: "Jade", isOn: false });
  mods = { mods: [mod("Jade"), second], lastUpdate: null };
  updates = ["Jade"];
  await open();
  expect(line("Jade")).toBe("Update available");
  // The new one has the name of the old one, and Modrinth has not answered about it.
  mods = { mods: [mod("Jade", { sha512: "another" }), second], lastUpdate: null };
  updates = () => new Promise(() => {});
  fireEvent.focus(window);
  await settle();
  expect(line("Jade")).not.toContain("Update available");
});

test("a library that was replaced says why it is off", async () => {
  mods = { mods: [mod("Glass"), mod("Glass", { file: "glass-old.jar.disabled", isOn: false, project: null, isReplaced: true })], lastUpdate: null };
  await open();
  const rows = screen.getAllByRole("row", { name: "Glass" }).map((row) => row.textContent);
  expect(rows[0]).not.toContain("in its place");
  expect(rows[1]).toContain("Another version of this mod is on in its place");
  expect(rows[1]).toContain("Turned off");
});

const SAVE = "Save these mods as a preset";
/** What the question about the preset says, line by line. */
const lines = (title = SAVE) => [...screen.getByRole("dialog", { name: title }).querySelectorAll(".dialog-content > p:not([role])")].map((one) => one.textContent);

test("the mods become a preset, which is shown then", async () => {
  portable = { mods: ["Jade", "Sodium", "Iris", "Lamps", "Candles"], pinned: ["Iris"], local: ["mine.jar", "other.jar"], off: ["Torches"], libraries: true, strays: ["Glass"], packs: [] };
  await open();
  await choose("Mods", SAVE);
  expect(lines()).toEqual([
    "5 mods go into the preset: Jade, Sodium, Iris and 2 more",
    "The libraries that they need come again when you apply the preset.",
    "On the version that you chose: Iris",
    "Added by hand, so a preset cannot hold them: mine.jar, other.jar",
    "Turned off, so they stay out: Torches",
    "Libraries that came with other mods. They come again if a mod of the preset needs them: Glass",
  ]);
  const name = screen.getByRole<HTMLInputElement>("textbox", { name: "Name of the preset" });
  expect(document.activeElement).toBe(name);
  expect(name.value).toBe("Fabric Performance");

  opening = () => fail({ code: "invalidInput", message: "Give the preset a name." });
  await press("Save");
  await screen.findByText("Give the preset a name.");

  // While it is saved the question says so and stays, because Cancel would not stop it.
  let answer = () => {};
  opening = () =>
    new Promise<null>((resolve) => {
      answer = () => resolve(null);
    });
  fireEvent.change(name, { target: { value: "Shaders" } });
  await press("Save");
  screen.getByText("The preset is being saved.");
  await press("Cancel");
  fireEvent(screen.getByRole("dialog"), new Event("cancel", { cancelable: true }));
  screen.getByRole("dialog", { name: SAVE });
  answer();
  expect(begun.at(-1)).toEqual(["save_as_preset", { instance: "modded", name: "Shaders", withPacks: false }]);
  await waitFor(() => expect(window.location.hash).toBe("#/preset/shaders%20and%20more"));
});

test("the packs of an instance go into its preset when the player wants them", async () => {
  const packs: Portable["packs"] = [
    { kind: "resource", known: ["Fancy", "Plain"], local: ["own.zip"], off: ["Dark"] },
    { kind: "shader", known: ["Mist"], local: [], off: [] },
  ];
  portable = { mods: ["Jade"], pinned: [], local: ["mine.jar"], off: [], libraries: false, strays: [], packs };
  await open();
  await choose("Mods", SAVE);
  const box = screen.getByRole<HTMLInputElement>("checkbox", { name: "Take its 3 packs along: Fancy, Plain, Mist" });
  expect(box.checked).toBe(false);
  expect(lines()).toEqual(["1 mod goes into the preset: Jade", "Added by hand, so a preset cannot hold them: mine.jar"]);
  fireEvent.click(box);
  // What cannot come along is said once somebody wants the packs.
  expect(lines()[1]).toBe("Added by hand, so a preset cannot hold them: mine.jar, own.zip");
  expect(lines()[2]).toBe("Turned off, so they stay out: Dark");
  await press("Save");
  expect(begun.at(-1)).toEqual(["save_as_preset", { instance: "modded", name: "Fabric Performance", withPacks: true }]);
  cleanup();

  // Without a mod for it they are what the preset is about.
  portable = { mods: [], pinned: [], local: [], off: [], libraries: false, strays: [], packs };
  await open();
  await choose("Mods", SAVE);
  expect(lines("Save these packs as a preset")).toEqual(["3 packs go into the preset: Fancy, Plain, Mist", "Added by hand, so a preset cannot hold them: own.zip", "Turned off, so they stay out: Dark"]);
  expect(screen.queryByRole("checkbox")).toBeNull();
  await press("Save");
  expect(begun.at(-1)).toEqual(["save_as_preset", { instance: "modded", name: "Fabric Performance", withPacks: true }]);
});

test("without a mod for a preset the question only says why", async () => {
  portable = { mods: [], pinned: [], local: ["mine.jar"], off: [], libraries: false, strays: [], packs: [] };
  await open();
  await choose("Mods", SAVE);
  expect(lines()).toEqual(["None of these mods can go into a preset.", "Added by hand, so a preset cannot hold them: mine.jar"]);
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  await press("Close");
  expect(screen.queryByRole("dialog")).toBeNull();

  portable = busy;
  await choose("Mods", SAVE);
  screen.getByText(busy.message);
  expect(screen.queryByRole("dialog")).toBeNull();
});
