import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { Begun, CoreError, InstanceMod, InstanceMods as Mods, ModRemoval, ModUpdates, RunningGame, Task } from "../core/bindings";
import { OPEN_TRAY } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";
import { InstanceMods } from "./InstanceMods";

const busy: CoreError = { code: "network", message: "Modrinth is busy. Try again later." };

/** What the core answers, and what it was asked to begin. */
let mods: Mods | CoreError;
let updates: string[] | CoreError | (() => Promise<string[]>);
/** The mods whose file Modrinth does not know. */
let unknown: string[];
/** The mods after files of the player have joined the lockfile, once Modrinth has answered. */
let joined: Mods | undefined;
/** How long a look at the folder takes, in milliseconds. */
let slow: number;
let begins: Begun;
let begun: unknown[];
/** The game, while it runs, and how often the tab said that mods are gone. */
let game: RunningGame | undefined;
let removals: number;
let removal: ModRemoval | CoreError;
/** What the core says to a change of a mod. */
let changes: () => Promise<null>;

function fail(answer: unknown): never {
  throw answer;
}

const mod = (name: string, more: Partial<InstanceMod> = {}): InstanceMod => ({ file: `${name}.jar`, name, project: name, isOn: true, base: (more.file ?? `${name}.jar`).replace(/\.disabled$/, ""), waiting: null, says: { id: name.toLowerCase(), version: "1.0" }, ...more });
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
  joined = undefined;
  slow = 0;
  begins = { type: "task", data: 7 };
  begun = [];
  game = undefined;
  removals = 0;
  removal = { libraries: [], unknown: [] };
  changes = () => Promise.resolve(null);
  mockIPC(async (command, args) => {
    if (command === "tasks") return [];
    if (command === "instance_mods") {
      if (slow > 0) await new Promise((done) => setTimeout(done, slow));
      return "code" in mods ? fail(mods) : mods;
    }
    if (command === "mod_updates") {
      const of = (newer: string[]): ModUpdates => {
        const isNew = joined !== undefined;
        mods = joined ?? mods;
        joined = undefined;
        return { newer, unknown, joined: isNew };
      };
      if (typeof updates === "function") return updates().then(of);
      return "code" in updates ? fail(updates) : of(updates);
    }
    if (command === "mod_removal") return "code" in removal ? fail(removal) : removal;
    begun.push([command, args]);
    if (command === "change_mods") return changes();
    return begins;
  }, { shouldMockEvents: true });
});

const Tab = () => <InstanceMods id="modded" tasks={useTasks()} game={game} onRemoved={() => removals++} />;
const open = async () => {
  render(<Tab />);
  // The events are heard once the tasks were asked for.
  await act(() => new Promise((done) => setTimeout(done, 5)));
};
const button = (name: string) => screen.getByRole("button", { name });
const line = (name: string) => screen.getByText(name, { selector: ".row-name *" }).closest(".row")!.querySelector(".row-line")!.textContent;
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
  expect(line("Strange")).toBe("Modrinth does not know this file as Strange · strange 1.0");
  expect(screen.getByText("Jade", { selector: ".row-name *" }).title).toBe("Jade");
  expect(line("Fabric API")).toBe("Update available");
  expect(line("Jade")).toBe("Turned off · Update available");
  expect(line("mine.jar")).toBe("Added by hand");
  expect(line("Old")).toBe("Turned off · Up to date");
  expect(line("Sodium")).toBe("Up to date");
  expect(screen.getByText("2 updates available.").parentElement!.textContent).toBe("2 updates available. Fabric API, Jade");
  const labels = screen.getAllByRole("button").map((one) => one.getAttribute("aria-label"));
  expect(labels.filter((label) => label?.startsWith("Update"))).toEqual(["Update all", "Update Fabric API", "Update Jade"]);
});

test("a file added by hand says what it is, until Modrinth knows it", async () => {
  const mine = mod("Mine", { project: null, says: { id: "mine", version: "1.4.0" }, isOn: false });
  const lamps = mod("lamps.jar", { project: null, says: { id: "", version: "2" } });
  mods = { mods: [lamps, mine], lastUpdate: null };
  let answer: (updates: string[]) => void = () => {};
  updates = () => new Promise((done) => (answer = done));
  await open();
  expect(line("lamps.jar")).toBe("Added by hand · 2");
  expect(line("Mine")).toBe("Turned off · Added by hand · mine 1.4.0");
  joined = { mods: [mod("Lamps", { file: "lamps.jar" }), mine], lastUpdate: null };
  await act(async () => {
    answer(["Lamps"]);
    await new Promise((done) => setTimeout(done, 5));
  });
  expect(line("Lamps")).toBe("Update available");
  expect(line("Mine")).toBe("Turned off · Added by hand · mine 1.4.0");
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

test("many names are cut short", async () => {
  const names = ["A", "B", "C", "D", "E"];
  mods = { mods: names.map((name) => mod(name)), lastUpdate: { names, at: 1_798_000_000 } };
  updates = names;
  await open();
  expect(screen.getByText("5 updates available.").parentElement!.textContent).toContain("A, B, C and 2 more");
  screen.getByText(/^Updated on \d+ Dec 2026: A, B, C and 2 more\. The files from before are kept until the next update\.$/);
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

test("one mod is updated, and its button says how far that is", async () => {
  await open();
  const update = button("Update Jade");
  await press("Update Jade");
  expect(begun).toEqual([["update_mods", { instance: "modded", project: "Jade" }]]);
  await send({}, "Jade");
  expect(update.textContent).toBe("Updating 40%");
  expect(update.getAttribute("aria-label")).toBe("Updating 40%: Jade. Open tasks");
  let opened = 0;
  window.addEventListener(OPEN_TRAY, () => opened++, { once: true });
  fireEvent.click(update);
  expect(opened).toBe(1);
  // The others wait for it.
  for (const name of ["Update all", "Update Fabric API"]) {
    expect(button(name).getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(button(name));
  }
  expect(begun).toHaveLength(1);

  mods = { mods: [mod("Fabric API"), mod("Jade", { file: "jade-2.jar" }), mod("Sodium")], lastUpdate: { names: ["Jade"], at: 1_798_000_000 } };
  // What is known of the others stays while the core asks again.
  updates = () => new Promise(() => {});
  await send({ state: { type: "finished" }, stage: "Updated: Jade", ended: 1, ending: 1 }, "Jade");
  await waitFor(() => expect(line("Jade")).toBe("Up to date"));
  expect(line("Fabric API")).toBe("Update available");
  expect(said()).toEqual(["Updated: Jade"]);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
});

test("all are updated with one press, and one press goes back", async () => {
  await open();
  await press("Update all");
  expect(begun).toEqual([["update_mods", { instance: "modded", project: null }]]);
  await send();
  screen.getByRole("button", { name: "Updating 40%: Mods. Open tasks" });
  expect(button("Update Jade").getAttribute("aria-disabled")).toBe("true");
  mods = { mods: [mod("Fabric API", { file: "api-2.jar" }), mod("Jade", { file: "jade-2.jar" })], lastUpdate: { names: ["Fabric API", "Jade"], at: 1_798_000_000 } };
  updates = ["Fabric API"];
  await send({ state: { type: "finished" }, stage: "Updated: Fabric API, Jade", ended: 1, ending: 1 });

  begins = { type: "task", data: 8 };
  await screen.findByText("Go back");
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
  // It stands below the mods, where the button was.
  const rows = document.querySelector(".rows")!;
  expect(rows.compareDocumentPosition(screen.getByText("The mods are as before the update"))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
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

test("a folder that cannot be read says why, and can be tried again", async () => {
  mods = { code: "storage", message: "The folder cannot be read." };
  updates = mods;
  await open();
  const alerts = screen.getAllByRole("alert").filter((alert) => alert.textContent);
  expect(alerts).toHaveLength(1);
  within(alerts[0]!).getByText("The folder cannot be read.");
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
const runs: RunningGame = { instance: "modded", name: "Fabric Performance", since: 1_798_000_000, stopping: false };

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

test("the switches wait for work with the mods and for a start of the game", async () => {
  await open();
  for (const work of ["mods", "update", "undo", "launch"] as const) {
    await send({ instance: { id: "modded", work, project: null } });
    expect(toggle("Jade").getAttribute("aria-disabled"), work).toBe("true");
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
  expect(line("On")).toBe("Turned on once the game has ended · Up to date");
  expect(line("Gone")).toBe("Removed once the game has ended");
  expect([isOn("Off"), isOn("On")]).toEqual([false, true]);
  expect(screen.queryByRole("switch", { name: "Gone" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Update Gone" })).toBeNull();

  changes = () => {
    mods = { mods: [mod("Gone")], lastUpdate: null };
    return Promise.resolve(null);
  };
  await press("Keep Gone");
  expect(begun).toEqual([["change_mods", { instance: "modded", files: ["Gone.jar"], change: "keep" }]]);
  expect(isOn("Gone")).toBe(true);
  expect(document.activeElement).toBe(screen.getByRole("group", { name: "Gone" }));
});

test("without a game what waits is done at the next start", async () => {
  const waits = [mod("Off", { waiting: "turnOff" }), mod("On", { isOn: false, waiting: "turnOn" }), mod("Gone", { waiting: "remove" })];
  mods = { mods: waits, lastUpdate: null };
  updates = [];
  await open();
  expect(line("Off")).toBe("Turned off when you play next · Up to date");
  expect(line("On")).toBe("Turned on when you play next · Up to date");
  expect(line("Gone")).toBe("Removed when you play next");
});

test("the mods are looked at again when the game has ended", async () => {
  game = runs;
  mods = { mods: [mod("Jade", { waiting: "turnOff" })], lastUpdate: null };
  updates = [];
  const { rerender } = render(<Tab />);
  await waitFor(() => expect(line("Jade")).toBe("Turned off once the game has ended · Up to date"));
  game = undefined;
  mods = { mods: [mod("Jade", { file: "Jade.jar.disabled", isOn: false })], lastUpdate: null };
  rerender(<Tab />);
  await waitFor(() => expect(line("Jade")).toBe("Turned off · Up to date"));
});

test("Remove offers what nothing else needs, and the next row gets the keyboard", async () => {
  removal = { libraries: [{ file: "glass.jar", name: "Glass" }, { file: "wax.jar", name: "Wax" }], unknown: [] };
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
  expect(document.activeElement).toBe(screen.getByRole("group", { name: "Sodium" }));
  // It would take the switch away from under the pointer.
  await click(screen.getByRole("switch", { name: "Sodium" }));
  expect(said()).toEqual(["Removed: Jade, Glass, Wax"]);
});

test("the libraries stay when the player says so, and when nobody knows what else needs them", async () => {
  removal = { libraries: [{ file: "glass.jar", name: "Glass" }], unknown: ["mine.jar"] };
  await open();
  const dialog = await menu("Jade");
  dialog.getByText("MC Launcher cannot tell what these other mods need: mine.jar.");
  const box = dialog.getByRole<HTMLInputElement>("checkbox");
  // It came after the question, which had the keyboard on Cancel.
  expect(document.activeElement).toBe(box);
  expect(box.getAttribute("aria-describedby")).toBe(dialog.getByText(/cannot tell/).id);
  expect(box.checked).toBe(false);
  fireEvent.click(box);
  expect(box.checked).toBe(true);
  fireEvent.click(box);
  await click(dialog.getByRole("button", { name: "Remove" }));
  expect(begun).toEqual([["change_mods", { instance: "modded", files: ["Jade.jar"], change: "remove" }]]);
});

test("without libraries, or without an answer about them, only the mod goes", async () => {
  await open();
  for (const answer of [{ libraries: [], unknown: ["mine.jar"] }, busy]) {
    removal = answer;
    const dialog = await menu("Jade");
    expect(dialog.queryByRole("checkbox")).toBeNull();
    expect(dialog.queryAllByText("MC Launcher cannot tell now which libraries only this mod needs. They stay.").length).toBe(answer === busy ? 1 : 0);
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
  expect(document.activeElement).toBe(screen.getByRole("group", { name: "Jade" }));
});

test("a mod that is there twice has two rows", async () => {
  mods = { mods: [mod("Jade"), mod("Jade", { file: "Jade.jar.disabled", isOn: false })], lastUpdate: null };
  await open();
  expect(screen.getAllByRole("switch", { name: "Jade" }).map((one) => one.getAttribute("aria-checked"))).toEqual(["true", "false"]);
});
