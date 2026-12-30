import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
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
  // The button is there once.
  fireEvent.click(screen.getByRole("button", { name: "More for Resource packs" }));
  expect(screen.getAllByRole("menuitem").map((entry) => entry.textContent)).toEqual(["Open the resource packs folder"]);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });

  const button = screen.getByRole("button", { name: "Add a file from this computer" });
  button.focus();
  fireEvent.click(button);
  await settle();
  expect(asked).toEqual(["choose_packs pvp"]);
  await send({ percent: 40 });
  // Play says how far it is.
  expect(screen.getByRole("status").textContent).toBe("");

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
  expect(screen.getByRole("status").textContent).toBe("");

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
