import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { Begun, CoreError, InstanceMod, InstanceMods as Mods, ModUpdates, Task } from "../core/bindings";
import { OPEN_TRAY } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";
import { InstanceMods } from "./InstanceMods";

const busy: CoreError = { code: "network", message: "Modrinth is busy. Try again later." };

/** What the core answers, and what it was asked to begin. */
let mods: Mods | CoreError;
let updates: string[] | CoreError | (() => Promise<string[]>);
/** The mods whose file Modrinth does not know. */
let unknown: string[];
let begins: Begun;
let begun: unknown[];

function fail(answer: unknown): never {
  throw answer;
}

const mod = (name: string, more: Partial<InstanceMod> = {}): InstanceMod => ({ file: `${name}.jar`, name, project: name, isOn: true, ...more });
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
  begins = { type: "task", data: 7 };
  begun = [];
  mockIPC(async (command, args) => {
    if (command === "tasks") return [];
    if (command === "instance_mods") return "code" in mods ? fail(mods) : mods;
    if (command === "mod_updates") {
      const of = (newer: string[]): ModUpdates => ({ newer, unknown });
      if (typeof updates === "function") return updates().then(of);
      return "code" in updates ? fail(updates) : of(updates);
    }
    begun.push([command, args]);
    return begins;
  }, { shouldMockEvents: true });
});

const Tab = () => <InstanceMods id="modded" tasks={useTasks()} />;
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
  mods = { mods: [mod("Fabric API"), mod("Jade", { isOn: false }), mod("mine.jar", { project: null }), mod("Old", { isOn: false }), mod("Sodium"), mod("Strange")], lastUpdate: null };
  await open();
  expect(line("Strange")).toBe("Not found on Modrinth");
  expect(screen.getByText("Jade", { selector: ".row-name *" }).title).toBe("Jade");
  expect(line("Fabric API")).toBe("Update available");
  expect(line("Jade")).toBe("Turned off · Update available");
  expect(line("mine.jar")).toBe("Added by hand");
  expect(line("Old")).toBe("Turned off · Up to date");
  expect(line("Sodium")).toBe("Up to date");
  expect(screen.getByText("2 updates available.").parentElement!.textContent).toBe("2 updates available. Fabric API, Jade");
  expect(screen.getAllByRole("button").map((one) => one.getAttribute("aria-label"))).toEqual(["Update all", "Update Fabric API", "Update Jade"]);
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
  expect(screen.queryByRole("button")).toBeNull();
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
