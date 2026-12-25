import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { CurrentSettings, SettingChange, WhenGameStarts } from "../core/bindings";
import { Settings } from "./Settings";

/** What the core has on the disk, and what it was asked to change. */
let saved: CurrentSettings;
let asked: WhenGameStarts[];
/** Answers a change instead of saving it. */
let refuse: ((value: WhenGameStarts) => unknown) | undefined;

/** Fails a command the way Tauri does: with the plain answer, not with an `Error`. */
function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  saved = { settings: { whenGameStarts: "keepOpen" }, problem: null };
  asked = [];
  refuse = undefined;
  mockIPC(async (command, args) => {
    if (command === "settings") return saved;
    if (command === "data_folder") return "D:\\Games\\data";
    if (command !== "change_setting") return null;
    const { data } = (args as { change: SettingChange }).change;
    asked.push(data);
    const refusal = refuse?.(data);
    if (refusal) fail(refusal);
    // The first change takes longer than those after it.
    if (asked.length === 1) await new Promise((done) => setTimeout(done, 30));
    saved = { settings: { whenGameStarts: data }, problem: null };
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

const gameStarts = () => screen.findByRole<HTMLSelectElement>("combobox", { name: "When a game starts" });
const choose = async (value: WhenGameStarts) => fireEvent.change(await gameStarts(), { target: { value } });
const problem = () => screen.getByRole("alert").textContent;

test("the screen begins with General and Game defaults, and More options is closed", async () => {
  const { container } = render(<Settings />);
  const choice = await gameStarts();

  expect(screen.getAllByRole("heading", { level: 2 }).slice(0, 2).map((title) => title.textContent)).toEqual([
    "General",
    "Game defaults",
  ]);
  expect([...choice.options].map((option) => option.text)).toEqual([
    "Keep the launcher open",
    "Minimise the launcher",
    "Close the launcher",
  ]);
  expect(choice.value).toBe("keepOpen");
  expect(container.querySelector("details")!.open).toBe(false);
  await screen.findByText("D:\\Games\\data");
  expect(problem()).toBe("");
});

test("a change is seen at once, is saved, and is there when the screen opens again", async () => {
  const { unmount } = render(<Settings />);

  await choose("close");
  expect((await gameStarts()).value).toBe("close");
  // Before it has been saved.
  unmount();
  render(<Settings />);

  expect((await gameStarts()).value).toBe("close");
  expect(asked).toEqual(["close"]);
});

test("changes in quick succession are saved in their order", async () => {
  render(<Settings />);

  await choose("minimise");
  await choose("close");

  await waitFor(() => expect(saved.settings.whenGameStarts).toBe("close"));
  expect(asked).toEqual(["minimise", "close"]);
  expect((await gameStarts()).value).toBe("close");
});

test("a change that cannot be saved is said and taken back, and the next one can work", async () => {
  refuse = () => ({ code: "storage", message: "The disk is full." });
  render(<Settings />);

  await choose("close");

  await waitFor(() => expect(problem()).toBe("The disk is full."));
  await waitFor(async () => expect((await gameStarts()).value).toBe("keepOpen"));

  refuse = undefined;
  await choose("minimise");
  await waitFor(() => expect(problem()).toBe(""));
  expect((await gameStarts()).value).toBe("minimise");
});

test("a later change stays when an earlier one could not be saved", async () => {
  refuse = (value) => value === "close" && { code: "storage", message: "The disk is full." };
  render(<Settings />);

  await choose("close");
  await choose("minimise");

  await waitFor(() => expect(saved.settings.whenGameStarts).toBe("minimise"));
  expect((await gameStarts()).value).toBe("minimise");
});

test("settings that cannot be read are said, and the usual ones are there to change", async () => {
  saved.problem = { code: "damagedFile", message: "The file launcher.json is damaged." };
  render(<Settings />);

  await waitFor(() => expect(problem()).toBe("The file launcher.json is damaged."));
  await choose("close");

  await waitFor(() => expect(problem()).toBe(""));
});
