import { mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CurrentSettings, Memory, SettingChange, WhenGameStarts } from "../core/bindings";
import { choose as chooseFrom, entriesOf } from "../parts/dropdown-in-tests";
import { Settings } from "./Settings";

/** What the core has on the disk, and what it was asked to change. */
let saved: CurrentSettings;
let asked: WhenGameStarts[];
/** Answers a change instead of saving it. */
let refuse: ((value: WhenGameStarts) => unknown) | undefined;
/** Holds up the next answer to "what are the settings". */
let hold: Promise<void> | undefined;
/** How many changes the core has ended with. */
let ended: number;
/** What the slider for the memory goes by. */
let memory: Memory | undefined;

/** Fails a command the way Tauri does: with the plain answer, not with an `Error`. */
function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  saved = { settings: { whenGameStarts: "keepOpen", java: {}, searchWorldNames: true, keptBackups: 5 }, problem: null };
  memory = {
    totalMb: 32768,
    spareMb: 28672,
    neededMb: 1024,
    leastMb: 512,
    mostMb: 16384,
    inherited: { value: 4096, origin: { type: "launcher" } },
  };
  asked = [];
  refuse = undefined;
  hold = undefined;
  ended = 0;
  mockIPC(async (command, args) => {
    if (command === "settings") {
      const now = saved;
      await hold;
      return now;
    }
    if (command === "data_folder") return "D:\\Games\\data";
    if (command === "app_info") return { name: "MC Launcher", version: "1.2.3", released: null };
    if (command === "memory") return memory ?? fail({ code: "unavailable", message: "The memory of this computer cannot be read." });
    if (command !== "change_setting") return null;
    const { change } = args as { change: SettingChange };
    if (change.type === "memory") {
      saved = { ...saved, settings: { ...saved.settings, java: { memoryMb: change.data } } };
      return null;
    }
    if (change.type === "searchWorldNames") {
      saved = { ...saved, settings: { ...saved.settings, searchWorldNames: change.data } };
    }
    if (change.type === "keptBackups") {
      saved = { ...saved, settings: { ...saved.settings, keptBackups: change.data ?? null } };
    }
    if (change.type !== "whenGameStarts") return null;
    const { data } = change;
    asked.push(data);
    const refusal = await refuse?.(data);
    if (refusal) fail(refusal);
    // The first change takes longer than those after it.
    if (asked.length === 1) await new Promise((done) => setTimeout(done, 30));
    saved = { settings: { ...saved.settings, whenGameStarts: data }, problem: null };
    ended++;
    return null;
  });
});

const gameStarts = () => screen.findByRole("combobox", { name: "When a game starts" });
const NAMES: Record<WhenGameStarts, string> = {
  keepOpen: "Keep MC Launcher open",
  minimise: "Minimise MC Launcher",
  close: "Close MC Launcher",
};
const choose = async (value: WhenGameStarts) => chooseFrom(await gameStarts(), NAMES[value]);
// The first one is that of the screen, and the other belongs to About.
const problem = () => screen.getAllByRole("alert")[0]!.textContent;

test("the settings are in groups with About at the end, and More options is closed", async () => {
  const { container } = render(<Settings />);
  const choice = await gameStarts();

  expect(screen.getAllByRole("heading", { level: 2 }).map((title) => title.textContent)).toEqual([
    "General",
    "Game defaults",
    "Help",
    "About",
  ]);
  expect(choice.textContent).toBe(NAMES.keepOpen);
  expect(entriesOf(choice)).toEqual(Object.values(NAMES));
  expect(container.querySelector("details")!.open).toBe(false);
  await screen.findByTitle("D:\\Games\\data");
  expect(problem()).toBe("");
});

test("More options holds plain rows, and there is no list of the Java runtimes", async () => {
  const { container } = render(<Settings />);
  await screen.findByTitle("D:\\Games\\data");

  const inside = container.querySelector("details .fold-rows")!;
  expect([...inside.children].map((part) => part.className)).toEqual(["row", "row", "row"]);
  expect(container.querySelector("details :is(h2, h3, table)")).toBeNull();
  expect(container.textContent).not.toContain("Java runtimes");
});

test("a change is seen at once, is saved, and is there when the screen opens again", async () => {
  const { unmount } = render(<Settings />);

  await choose("close");
  expect((await gameStarts()).textContent).toBe(NAMES.close);
  // Before it has been saved.
  unmount();
  render(<Settings />);

  expect((await gameStarts()).textContent).toBe(NAMES.close);
  expect(asked).toEqual(["close"]);
});

test("changes in quick succession are saved in their order", async () => {
  render(<Settings />);

  await choose("minimise");
  await choose("close");

  await waitFor(() => expect(ended).toBe(2));
  expect(asked).toEqual(["minimise", "close"]);
  expect(saved.settings.whenGameStarts).toBe("close");
  expect((await gameStarts()).textContent).toBe(NAMES.close);
});

test("an answer from before a change does not take the change back", async () => {
  render(<Settings />);
  await gameStarts();
  let goOn = () => {};
  hold = new Promise((done) => (goOn = done));
  await choose("minimise");
  await waitFor(() => expect(ended).toBe(1));

  // The screen has asked what holds after the first change, and has no answer yet.
  refuse = () => new Promise((done) => setTimeout(done, 100));
  await choose("close");
  goOn();
  const seen = [];
  while (ended < 2) {
    seen.push((await gameStarts()).textContent);
    await new Promise((done) => setTimeout(done, 0));
  }

  expect(new Set(seen)).toEqual(new Set([NAMES.close]));
});

test("after a change that broke, the next one is still saved", async () => {
  // Not an error of the core, which is an answer, but a mistake in the program.
  let breakNow = () => {};
  const later = new Promise<void>((done) => (breakNow = done));
  refuse = (value) => value === "close" && later.then(() => new Error("no such command"));
  render(<Settings />);

  await choose("close");
  await choose("minimise");
  // Only now, so that the second change always waits behind it.
  breakNow();

  await waitFor(() => expect(saved.settings.whenGameStarts).toBe("minimise"));
});

test("a change that cannot be saved is said and taken back, and the next one can work", async () => {
  refuse = () => ({ code: "storage", message: "The disk is full." });
  render(<Settings />);

  await choose("close");

  await waitFor(() => expect(problem()).toBe("The disk is full."));
  await waitFor(async () => expect((await gameStarts()).textContent).toBe(NAMES.keepOpen));

  refuse = undefined;
  await choose("minimise");
  await waitFor(() => expect(problem()).toBe(""));
  expect((await gameStarts()).textContent).toBe(NAMES.minimise);
});

test("a later change stays when an earlier one could not be saved", async () => {
  refuse = (value) => value === "close" && { code: "storage", message: "The disk is full." };
  render(<Settings />);

  await choose("close");
  await choose("minimise");

  await waitFor(() => expect(saved.settings.whenGameStarts).toBe("minimise"));
  expect((await gameStarts()).textContent).toBe(NAMES.minimise);
});

test("settings that cannot be read are said, and the usual ones are there to change", async () => {
  saved.problem = { code: "damagedFile", message: "The file launcher.json is damaged." };
  render(<Settings />);

  await waitFor(() => expect(problem()).toBe("The file launcher.json is damaged."));
  await choose("close");

  await waitFor(() => expect(problem()).toBe(""));
});

test("the memory for every game is set by a slider, which begins with what is usual on this computer", async () => {
  render(<Settings />);
  const slider = await screen.findByRole<HTMLInputElement>("slider", { name: "Memory for the game" });
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  expect([slider.min, slider.max, slider.step]).toEqual(["512", "16384", "512"]);
  screen.getByText("This computer has 32 GB.");

  fireEvent.input(slider, { target: { value: "6656" } });
  expect(slider.getAttribute("aria-valuetext")).toBe("6.5 GB");
  expect(saved.settings.java).toEqual({});
  fireEvent.change(slider);

  await waitFor(() => expect(saved.settings.java).toEqual({ memoryMb: 6656 }));
  expect(slider.getAttribute("aria-valuetext")).toBe("6.5 GB");
  // The other settings stay.
  expect((await gameStarts()).textContent).toBe(NAMES.keepOpen);
});

test("a memory that the computer does not tell is said in its row", async () => {
  memory = undefined;
  render(<Settings />);

  const row = (await screen.findByText("The memory of this computer cannot be read.")).closest(".row")!;
  expect(row.textContent).toBe("Memory for the gameThe memory of this computer cannot be read.");
  expect(row.querySelector("[role=alert]")).not.toBeNull();
});

test("an amount that leaves little for the computer, or too little for the game, is warned of", async () => {
  const { container } = render(<Settings />);
  const slider = await screen.findByRole("slider", { name: "Memory for the game" });
  const row = () => container.querySelector(".row:has([role=slider], [type=range])")!.textContent;
  expect(row()).not.toContain("This leaves little");

  memory!.spareMb = 8192;
  fireEvent.change(slider, { target: { value: slider.getAttribute("max") } });
  expect(row()).toContain("This leaves little for Windows and other programs.");
  fireEvent.change(slider, { target: { value: slider.getAttribute("min") } });
  expect(row()).toContain("The game needs about 1 GB.");
});

test("the search in world names is switched off and on under More options", async () => {
  render(<Settings />);
  const search = () => screen.findByRole("switch", { name: "Search in world names", hidden: true });
  expect((await search()).getAttribute("aria-checked")).toBe("true");
  expect((await search()).closest("details")).not.toBeNull();

  for (const isOn of [false, true]) {
    fireEvent.click(await search());
    expect((await search()).getAttribute("aria-checked")).toBe(String(isOn));
    await waitFor(() => expect(saved.settings.searchWorldNames).toBe(isOn));
    // The closed section says that something in it is not as usual.
    expect(screen.queryAllByText("Changed")).toHaveLength(isOn ? 0 : 1);
  }
});

test("the screen says why there are no settings to show", async () => {
  const message = "Something went wrong inside MC Launcher. Try again.";
  mockIPC((command) => {
    if (command === "settings") fail({ code: "internal", message });
    if (command === "data_folder") return "D:\\Games\\data";
    return null;
  });
  render(<Settings />);

  const words = await screen.findByText(message);
  expect(words.closest("[role=alert]")).not.toBeNull();
});

test("the player chooses how many backups of a world are kept", async () => {
  saved = { ...saved, settings: { ...saved.settings, keptBackups: 7 } };
  render(<Settings />);
  fireEvent.click(await screen.findByText("More options"));
  const kept = await screen.findByRole("combobox", { name: /^World backups kept/, hidden: true });
  // A number that somebody wrote into the file is there as well.
  expect(entriesOf(kept)).toEqual(["3", "5", "7", "10", "20", "All"]);
  screen.getByText("Changed");
  chooseFrom(kept, "All");
  await waitFor(() => expect(saved.settings.keptBackups).toBeNull());
  expect(kept.textContent).toContain("All");
  chooseFrom(kept, "5");
  await waitFor(() => expect(saved.settings.keptBackups).toBe(5));
  expect(screen.queryByText("Changed")).toBeNull();
});
