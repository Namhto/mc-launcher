import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CurrentSettings, JavaRuntime, Memory, SettingChange, SignIn, WhenGameStarts } from "../core/bindings";
import { choose as chooseFrom, entriesOf } from "../parts/dropdown-in-tests";
import { Settings } from "./Settings";

const signedOut: SignIn = { type: "signedOut", problem: null, failed: null };
const signedIn: SignIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };

let runtimes: JavaRuntime[];
const everyRuntime: JavaRuntime[] = [
  { version: "25.0.5", serves: "since26_1", installed: true },
  { version: "21.0.13", serves: "from1_20_5To1_21_11", installed: false },
  { version: "17", serves: "from1_18To1_20_4", installed: false },
  { version: "16.0.1", serves: "only1_17", installed: false },
  { version: "8u51", serves: "upTo1_16_5", installed: true },
  { version: "29.0.1", serves: "others", installed: true },
];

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
let memory: Memory;
/** How often the player was signed out, and what the core answers in place of it. */
let signedOutTimes: number;
let staysSignedIn: object | undefined;

/** Fails a command the way Tauri does: with the plain answer, not with an `Error`. */
function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  saved = { settings: { whenGameStarts: "keepOpen", java: {} }, problem: null };
  memory = {
    totalMb: 32768,
    spareMb: 28672,
    neededMb: 1024,
    leastMb: 512,
    mostMb: 16384,
    inherited: { value: 4096, origin: { type: "launcher" } },
  };
  runtimes = everyRuntime;
  asked = [];
  refuse = undefined;
  hold = undefined;
  ended = 0;
  signedOutTimes = 0;
  staysSignedIn = undefined;
  mockIPC(async (command, args) => {
    if (command === "settings") {
      const now = saved;
      await hold;
      return now;
    }
    if (command === "data_folder") return "D:\\Games\\data";
    if (command === "java_runtimes") return runtimes;
    if (command === "memory") return memory;
    if (command === "tasks") return [];
    if (command === "sign_out") {
      if (staysSignedIn) fail(staysSignedIn);
      signedOutTimes++;
    }
    if (command !== "change_setting") return null;
    const { change } = args as { change: SettingChange };
    if (change.type === "memory") {
      saved = { ...saved, settings: { ...saved.settings, java: { memoryMb: change.data } } };
      return null;
    }
    const { data } = change;
    asked.push(data);
    const refusal = await refuse?.(data);
    if (refusal) fail(refusal);
    // The first change takes longer than those after it.
    if (asked.length === 1) await new Promise((done) => setTimeout(done, 30));
    saved = { settings: { ...saved.settings, whenGameStarts: data }, problem: null };
    ended++;
    return null;
  }, { shouldMockEvents: true });
});

const gameStarts = () => screen.findByRole("combobox", { name: "When a game starts" });
const NAMES: Record<WhenGameStarts, string> = {
  keepOpen: "Keep MC Launcher open",
  minimise: "Minimise MC Launcher",
  close: "Close MC Launcher",
};
const choose = async (value: WhenGameStarts) => chooseFrom(await gameStarts(), NAMES[value]);
const problem = () => screen.getByRole("alert").textContent;

test("the screen begins with General and Game defaults, and More options is closed", async () => {
  const { container } = render(<Settings signIn={signedOut} />);
  const choice = await gameStarts();

  expect(screen.getAllByRole("heading", { level: 2 }).slice(0, 2).map((title) => title.textContent)).toEqual([
    "General",
    "Game defaults",
  ]);
  expect(choice.textContent).toBe(NAMES.keepOpen);
  expect(entriesOf(choice)).toEqual(Object.values(NAMES));
  expect(container.querySelector("details")!.open).toBe(false);
  await screen.findByText("D:\\Games\\data");
  expect(problem()).toBe("");
});

test("More options says which Java each version of the game runs on", async () => {
  render(<Settings signIn={signedOut} />);
  const table = await screen.findByRole<HTMLTableElement>("table", { name: "Java runtimes", hidden: true });

  expect([...table.rows].map((row) => [...row.cells].map((cell) => cell.textContent))).toEqual([
    ["Runtime", "Used for", "Status"],
    ["25.0.5", "26.1 and newer", "Installed"],
    ["21.0.13", "1.20.5 to 1.21.11", "Not needed yet"],
    ["17", "1.18 to 1.20.4", "Not needed yet"],
    ["16.0.1", "1.17", "Not needed yet"],
    ["8u51", "1.16.5 and older", "Installed"],
    ["29.0.1", "Other versions", "Installed"],
  ]);
  expect(table.closest("details")).not.toBeNull();
});

test("a Java that an install brings is shown as installed while the screen is open", async () => {
  render(<Settings signIn={signedOut} />);
  const cell = () => screen.findByText("21.0.13").then((found) => found.closest("tr")!.cells[2]!.textContent);
  expect(await cell()).toBe("Not needed yet");
  // The events are heard once the tasks were asked for.
  await act(() => new Promise((done) => setTimeout(done, 0)));

  runtimes = everyRuntime.map((one) => ({ ...one, installed: true }));
  const task = { id: 1, title: "Survival: getting the game", stage: "", percent: 100, ended: 1, ending: 1 };
  await act(() => emit("core-event", { type: "task", data: { ...task, state: { type: "finished" } } }));

  await waitFor(async () => expect(await cell()).toBe("Installed"));
});

test("a change is seen at once, is saved, and is there when the screen opens again", async () => {
  const { unmount } = render(<Settings signIn={signedOut} />);

  await choose("close");
  expect((await gameStarts()).textContent).toBe(NAMES.close);
  // Before it has been saved.
  unmount();
  render(<Settings signIn={signedOut} />);

  expect((await gameStarts()).textContent).toBe(NAMES.close);
  expect(asked).toEqual(["close"]);
});

test("changes in quick succession are saved in their order", async () => {
  render(<Settings signIn={signedOut} />);

  await choose("minimise");
  await choose("close");

  await waitFor(() => expect(ended).toBe(2));
  expect(asked).toEqual(["minimise", "close"]);
  expect(saved.settings.whenGameStarts).toBe("close");
  expect((await gameStarts()).textContent).toBe(NAMES.close);
});

test("an answer from before a change does not take the change back", async () => {
  render(<Settings signIn={signedOut} />);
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
  render(<Settings signIn={signedOut} />);

  await choose("close");
  await choose("minimise");
  // Only now, so that the second change always waits behind it.
  breakNow();

  await waitFor(() => expect(saved.settings.whenGameStarts).toBe("minimise"));
});

test("a change that cannot be saved is said and taken back, and the next one can work", async () => {
  refuse = () => ({ code: "storage", message: "The disk is full." });
  render(<Settings signIn={signedOut} />);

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
  render(<Settings signIn={signedOut} />);

  await choose("close");
  await choose("minimise");

  await waitFor(() => expect(saved.settings.whenGameStarts).toBe("minimise"));
  expect((await gameStarts()).textContent).toBe(NAMES.minimise);
});

test("settings that cannot be read are said, and the usual ones are there to change", async () => {
  saved.problem = { code: "damagedFile", message: "The file launcher.json is damaged." };
  render(<Settings signIn={signedOut} />);

  await waitFor(() => expect(problem()).toBe("The file launcher.json is damaged."));
  await choose("close");

  await waitFor(() => expect(problem()).toBe(""));
});

test("the player signs out here, and a second press does nothing", async () => {
  const { rerender } = render(<Settings signIn={signedIn} />);
  screen.getByText(/^Signed in as PixelMarten\./);

  const signOut = screen.getByRole("button", { name: "Sign out" });
  signOut.focus();
  fireEvent.click(signOut);
  await waitFor(() => expect(signedOutTimes).toBe(1));
  rerender(<Settings signIn={signedOut} />);

  // The keyboard goes on from here, and no button is where that one was.
  expect(document.activeElement).toBe(screen.getByText("Nobody is signed in."));
  expect(screen.queryByRole("button", { name: /^Sign/ })).toBeNull();
});

test("a session that was not renewed is said beside the name, and the way out stays", async () => {
  const stay = "When you sign out, your instances and worlds stay on this computer.";
  const notRenewed = { code: "notRenewed" as const, message: "Your session was not renewed." };
  const { rerender } = render(<Settings signIn={{ ...signedIn, problem: notRenewed }} />);
  await screen.findByRole("combobox");

  screen.getByText("Signed in as PixelMarten. Your session was not renewed.");
  screen.getByRole("button", { name: "Sign out" });
  // The player has nothing to do about it.
  expect(problem()).toBe("");

  const ofAChild = { code: "account" as const, message: "This account belongs to a child." };
  rerender(<Settings signIn={{ ...signedIn, problem: ofAChild }} />);
  expect(problem()).toBe(ofAChild.message);
  screen.getByText(
    "Signed in as PixelMarten. You do not have to sign out: once that is put right, MC Launcher renews your session by itself.",
  );

  const notKept = { code: "storage" as const, message: "Windows did not keep your sign-in." };
  rerender(<Settings signIn={{ ...signedIn, problem: notKept }} />);
  expect(problem()).toBe(notKept.message);
  screen.getByText(`Signed in as PixelMarten. ${stay}`);
});

test("a sign-in that did not work is told on its own screen and not here", async () => {
  for (const code of ["signIn", "account", "network", "cancelled"] as const) {
    const problem = { code, message: "It did not work." };
    const { unmount } = render(<Settings signIn={{ type: "signedOut", problem, failed: "xbox" }} />);
    await screen.findByRole("combobox");
    expect(screen.queryByText("It did not work.")).toBeNull();
    screen.getByText("Nobody is signed in.");
    unmount();
  }
});

test("a sign-in that ends by itself says why, and the keyboard is not lost", async () => {
  const over = { code: "signInOver" as const, message: "Microsoft wants to see you again." };
  const { rerender } = render(<Settings signIn={signedIn} />);
  const select = await screen.findByRole("combobox");

  screen.getByRole("button", { name: "Sign out" }).focus();
  rerender(<Settings signIn={{ type: "signedOut", problem: over, failed: null }} />);
  expect(problem()).toBe(over.message);
  expect(document.activeElement).toBe(screen.getByText("Nobody is signed in."));

  // The keyboard is not taken from anywhere else.
  rerender(<Settings signIn={signedIn} />);
  screen.getByRole("button", { name: "Sign out" }).focus();
  select.focus();
  rerender(<Settings signIn={signedOut} />);
  expect(document.activeElement).toBe(select);
  expect(problem()).toBe("");
});

test("a sign-in that is going on is not called nobody", () => {
  render(<Settings signIn={{ type: "inBrowser" }} />);

  screen.getByText("A sign-in is going on.");
  expect(screen.queryByRole("button", { name: /^Sign/ })).toBeNull();
});

test("after a sign-out that did not work, a setting that cannot be saved is said", async () => {
  staysSignedIn = { code: "storage", message: "You are still signed in." };
  refuse = () => ({ code: "storage", message: "The disk is full." });
  render(<Settings signIn={signedIn} />);
  fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
  await waitFor(() => expect(problem()).toBe("You are still signed in."));

  await choose("close");

  await waitFor(() => expect(problem()).toBe("The disk is full."));
});

test("a sign-out that does not work is said, until the next one works", async () => {
  staysSignedIn = { code: "storage", message: "You are still signed in." };
  render(<Settings signIn={signedIn} />);
  const press = () => fireEvent.click(screen.getByRole("button", { name: "Sign out" }));

  press();
  await waitFor(() => expect(problem()).toBe("You are still signed in."));

  staysSignedIn = undefined;
  press();
  await waitFor(() => expect(signedOutTimes).toBe(1));
  expect(problem()).toBe("");
});

test("nothing is said about the account before the core has said how it stands", async () => {
  render(<Settings signIn={undefined} />);
  await gameStarts();

  expect(screen.queryByRole("button", { name: /^Sign/ })).toBeNull();
  expect(screen.getByRole("region", { name: "Account" }).textContent).toBe("Account");
});

test("the memory for every game is set by a slider, which begins with what is usual on this computer", async () => {
  render(<Settings signIn={signedOut} />);
  const slider = await screen.findByRole<HTMLInputElement>("slider", { name: "Memory for the game" });
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  expect([slider.min, slider.max, slider.step]).toEqual(["512", "16384", "512"]);
  screen.getByText("This computer has 32 GB, so 28 GB are left for Windows and other programs.");

  fireEvent.input(slider, { target: { value: "6656" } });
  screen.getByText("This computer has 32 GB, so 25.5 GB are left for Windows and other programs.");
  expect(saved.settings.java).toEqual({});
  fireEvent.change(slider);

  await waitFor(() => expect(saved.settings.java).toEqual({ memoryMb: 6656 }));
  expect(slider.getAttribute("aria-valuetext")).toBe("6.5 GB");
  // The other settings stay.
  expect((await gameStarts()).textContent).toBe(NAMES.keepOpen);
});
