import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { AddedPacks, CoreError, Drag, InstancePack, RefusedPack, Task } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { useTasks } from "../tasks/useTasks";
import { InstancePacks } from "./InstancePacks";

/** What the core has, and what comes of the files that the player chooses or drops. */
let packs: InstancePack[] | CoreError;
let added: AddedPacks | CoreError;
let asked: string[];
let icons: ReturnType<typeof iconsInTests>;
/** How many packs the screen knows of before the tab has looked. */
let count: number;

const pack = (name: string, more: Partial<InstancePack> = {}): InstancePack => ({ file: `${name}.zip`, name, description: `What ${name} draws`, formats: { from: "15", to: "15" }, fault: null, stamp: "1", ...more });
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
  icons = iconsInTests({ "Fancy.zip": { picture: "data:image/png;base64,AA" } });
  mockIPC((command, args) => {
    if (command === "tasks") return [];
    if (command === "icons") return icons.answer(args);
    if (command === "instance_packs") return "code" in packs ? fail(packs) : packs;
    asked.push(`${command} ${(args as { instance: string }).instance}`);
    if (command === "show_packs_folder") return null;
    return "code" in added ? fail(added) : added;
  }, { shouldMockEvents: true });
});

const Tab = () => <InstancePacks id="pvp" tasks={useTasks()} count={count} />;
const settle = () => act(() => new Promise((done) => setTimeout(done, 5)));
const open = async () => {
  render(<Tab />);
  await settle();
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
const problems = () => screen.getAllByRole("alert").map((one) => one.textContent).join("");
const area = () => document.querySelector(".drop-files");

test("each pack has its name, its description and its picture", async () => {
  await open();

  expect(names()).toEqual(["Fancy", "Plain"]);
  const fancy = screen.getByRole("row", { name: "Fancy" });
  expect(fancy.textContent).toBe("FancyWhat Fancy draws");
  expect(fancy.querySelector("img")!.getAttribute("src")).toBe("data:image/png;base64,AA");
  expect(screen.getByRole("row", { name: "Plain" }).querySelector("img")).toBeNull();
  expect(icons.asked).toEqual(["Fancy.zip", "Plain.zip"].map((file) => ({ type: "pack", data: { instance: "pvp", file } })));
});

test("the pack formats are shown when the player asks for them", async () => {
  packs = [pack("Fancy"), pack("Newer", { formats: { from: "88.1", to: "104" } }), pack("Silent", { formats: null })];
  await open();
  expect(screen.queryByRole("columnheader", { name: "Pack format" })).toBeNull();

  await choose("Show pack formats", "menuitemcheckbox");

  expect(screen.getByRole("columnheader", { name: "Pack format" })).toBeTruthy();
  expect(screen.getAllByRole("cell").map((cell) => cell.textContent)).toEqual(["15", "88.1–104", "Not given"]);
  // In a narrow window it stands below the name.
  expect([...document.querySelectorAll(".mods-narrow")].map((line) => line.textContent)).toEqual(["Pack format: 15", "Pack format: 88.1–104", "Pack format: Not given"]);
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

  const button = screen.getByRole("button", { name: "Add a file from this computer" });
  button.focus();
  fireEvent.click(button);
  await settle();
  expect(asked).toEqual(["choose_packs pvp"]);
  await send({ percent: 40 });
  expect(screen.getByRole("status").textContent).toBe("Adding packs 40%");

  packs = [pack("Fancy")];
  await send({ state: { type: "finished" }, stage: "Added: Fancy", ending: 1 });
  await settle();

  expect(names()).toEqual(["Fancy"]);
  expect(screen.getByRole("status").textContent).toBe("Added: Fancy");
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Resource packs" }));
});

test("files that are no packs are named with the reason, and the first ones only", async () => {
  added = { ...begins, ...refuses({ name: "a.rar", why: "noZip" }, { name: "b.zip", why: "unsafe" }, { name: "c.zip", why: "noPack" }, { name: "d.zip", why: "damaged" }, { name: "e.zip", why: "damaged" }), begun: begins.begun };
  await open();
  await choose("Add a file from this computer");

  expect(problems()).toMatch(/^a\.rar was not added\. A resource pack is a zip file\..* b\.zip was not added\. Some of its files .* c\.zip was not added\. It has no pack\.mcmeta .* 2 more files were not added\.$/);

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
  expect(screen.getByRole("status").textContent).toBe("");

  packs = { code: "storage", message: "The folder cannot be read." };
  await act(() => window.dispatchEvent(new Event("focus")));
  await settle();
  // What was there is still shown.
  expect(problems()).toBe("The disk is full.The folder cannot be read.");
  expect(names()).toEqual(["Fancy", "Plain"]);
});

test("the folder opens from the menu", async () => {
  await open();
  await choose("Open the resource packs folder");
  expect(asked).toEqual(["show_packs_folder pvp"]);
});
