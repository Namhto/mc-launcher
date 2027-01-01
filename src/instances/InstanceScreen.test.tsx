import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, beforeEach, expect, onTestFinished, test, vi } from "vitest";
import type { Begun, CoreError, FabricVersions, GameWindow, Instance, InstanceChange, Memory, RunningGame, SignIn, Task } from "../core/bindings";
import { lastApplied, setLastApplied } from "../presets/lastApplied";
import { addressOfInstance } from "../shell/route";
import { clock } from "../tasks/format";
import { OPEN_TRAY } from "../tasks/going";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { InstanceScreen } from "./InstanceScreen";
import { InstancesScreen } from "./InstancesScreen";

const signedIn: SignIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };
const signedOut: SignIn = { type: "signedOut", problem: null, failed: null };
const refusal: CoreError = { code: "invalidInput", message: "Give the instance a name." };

/** What the core has on the disk, and what it was asked for. */
let saved: Instance[];
let asked: unknown[];
let usual: GameWindow;
/** Why the core does not check the files. */
let noCheck: CoreError | undefined;
let begun: Begun;
/** How many milliseconds the core needs to read the instances. */
let readingTakes = 0;
/** How often the worlds were looked at. */
let worldsAsked: number;
/** What Fabric says, or why it does not. */
let fabric: FabricVersions | CoreError;
/** The mods that ask for a newer loader, and which they need. */
let asking: [string, string][];
/** Why the core does not stop a game. */
let stopRefusal = "";
/** Whether the file of an instance cannot be written. */
let isReadOnly = false;
const notSaved: CoreError = { code: "storage", message: "MC Launcher could not save the file." };
/** Refuses a change with this name. */
const REFUSED = "";

function fail(answer: unknown): never {
  throw answer;
}

/** What the slider for the memory goes by, on a computer with so many gigabytes. */
const memory = (total: number): Memory => ({
  totalMb: total * 1024,
  spareMb: (total - 4) * 1024,
  neededMb: 1024,
  leastMb: 512,
  mostMb: 16384,
  inherited: { value: 4096, origin: { type: "launcher" } },
});

/** What a preset of the instances has, when one has something. */
let presetMemory: number | undefined;

afterEach(() => window.history.replaceState(null, "", "/"));

beforeEach(() => {
  presetMemory = undefined;
  saved = [
    {
      id: "survival",
      name: "Survival",
      game: { version: "26.4.1", type: "release" },
      loader: null,
      worlds: 0,
      mods: 0,
      resourcePacks: 0, shaderPacks: 0, packInGame: false,
      lastPlayed: null,
      window: null,
      java: {},
      installed: true,
      colour: "green",
      presets: [],
      modpack: false,
    },
  ];
  asked = [];
  usual = "maximised";
  noCheck = undefined;
  begun = { type: "task", data: 7 };
  readingTakes = 0;
  worldsAsked = 0;
  isReadOnly = false;
  const all = ["0.21.0-beta.1", "0.20.1", "0.19.3"].map((version) => ({ version, stable: version === "0.20.1" }));
  fabric = { support: { type: "supported", data: { usual: "0.20.1", all } }, problem: null };
  asking = [];
  mockIPC(async (command, args) => {
    if (command === "tasks" || command === "running_games") return [];
    if (command === "presets") return { all: [{ id: "mine" }], unusable: [] };
    if (command === "instance_mods") return { mods: [], lastUpdate: null };
    if (command === "instance_packs") return [];
    if (command === "worlds") worldsAsked += 1;
    if (command === "worlds") return [{ folder: "Oakridge", shownFolder: "Oakridge", name: "Oakridge", mode: "survival", lastPlayed: null, size: 1024, savedIn: null, fault: null, picture: null }];
    if (command === "has_iris") return true;
    if (command === "pack_updates") return { newer: [], known: [], unknown: [], joined: false };
    if (command === "mod_updates") return { newer: [], left: [], known: [], unknown: [], joined: false };
    if (command === "game_log") return { lines: [], first: 0, next: 0 };
    if (command === "memory") return { ...memory(16), ...(presetMemory && { inherited: { value: presetMemory, origin: { type: "preset", data: "heavy" } } }) };
    if (command === "settings") {
      return { settings: { whenGameStarts: "keepOpen", gameWindow: usual }, problem: null };
    }
    // Without a timer when there is nothing to wait for: on a busy computer it can come after those of the test.
    if (command === "instance" && readingTakes) await new Promise((done) => setTimeout(done, readingTakes));
    if (command === "instances") return { all: structuredClone(saved), unusable: [] };
    if (command === "instance") {
      const { id } = args as { id: string };
      const there = saved.find((one) => one.id === id);
      if (there) return structuredClone(there);
      fail({ ...refusal, message: id === "broken" ? "Damaged." : "This instance is not there any more." });
    }
    if (command === "fabric_versions") return "code" in fabric ? fail(fabric) : fabric;
    if (command === "loader_too_old") {
      const { loader } = args as { loader: string };
      const mods = asking.filter(([, needed]) => needed > loader);
      return mods.length ? { mods: mods.map(([name]) => name), needed: mods.map(([, needed]) => needed).sort().at(-1) } : null;
    }
    asked.push([command, args]);
    if (command === "verify_instance") return noCheck ? fail(noCheck) : begun;
    if (command === "play") fail(refusal);
    if (command === "stop_game" && stopRefusal) fail({ code: "unavailable", message: stopRefusal });
    if (command === "add_fabric") {
      await new Promise((done) => setTimeout(done, 20));
      if ("code" in fabric) fail(fabric);
      const { support, problem } = fabric;
      if (support.type === "notSupported") fail(problem);
      if (isReadOnly) fail(notSaved);
      saved = saved.map((instance) => ({ ...instance, loader: { kind: "fabric", version: support.data.usual } }));
      return saved[0];
    }
    if (command !== "change_instance") return null;
    const { change } = args as { change: InstanceChange };
    // The first change takes longer than those after it.
    if (asked.length === 1) await new Promise((done) => setTimeout(done, 20));
    if (change.data === REFUSED) fail(refusal);
    if (isReadOnly) fail(notSaved);
    saved = saved.map((instance) =>
      change.type === "memory"
        ? { ...instance, java: { memoryMb: change.data } }
        : { ...instance, [change.type]: change.data },
    );
    return saved[0];
  }, { shouldMockEvents: true });
});

/** Opens the settings, unless the address says something else. */
const open = async (id = "survival", signIn: SignIn | undefined = signedIn) => {
  if (!window.location.hash) window.location.hash = addressOfInstance(id, "settings");
  render(<InstanceScreen id={id} signIn={signIn} heading={createRef()} />);
  // The events are heard once the tasks were asked for.
  await act(() => new Promise((done) => setTimeout(done, 5)));
};
const title = () => screen.getByRole("heading", { level: 1 }).textContent;
const problem = () => screen.getByRole("alert").textContent;
const name = () => screen.getByRole<HTMLInputElement>("textbox", { name: "Name" });
const size = () => screen.getByRole("combobox", { name: "Game window" });
const type = (value: string) => {
  fireEvent.change(name(), { target: { value } });
  fireEvent.blur(name());
};

test("the screen of an instance says what it is and begins with its settings", async () => {
  await open();

  expect(title()).toBe("Survival");
  expect(screen.getByRole("link", { name: "Instances" }).getAttribute("href")).toBe("#/instances");
  expect(screen.getByRole("link", { name: "Settings" }).getAttribute("aria-current")).toBe("page");
  expect(document.querySelector(".screen-head .instance-tags")!.textContent).toBe("26.4.1 Vanilla");
  // The memory comes first and is the only group with a heading.
  expect(screen.getAllByRole("heading", { level: 2 }).map((title) => title.textContent)).toEqual(["Memory for the game"]);
  expect(document.querySelector(".tab-settings")!.firstElementChild).toBe(screen.getByRole("region", { name: "Memory for the game" }));
  const names = [...document.querySelectorAll(".tab-settings > .rows .row-name")].map((name) => name.textContent);
  expect(names).toEqual(["Name", "Game window"]);
  expect(screen.queryByText("Game version")).toBeNull();
  expect(document.querySelector("details")!.open).toBe(false);
  expect(problem()).toBe("");
});

test.each([
  ["27.1-snapshot-3", "snapshot", "27.1-snapshot-3 Snapshot Vanilla"],
  ["b1.7.3", "old", "b1.7.3 Old version Vanilla"],
] as const)("the head says that %s is no release", async (version, type, tags) => {
  saved = [{ ...saved[0]!, game: { version, type } }];
  await open();

  expect(document.querySelector(".screen-head .instance-tags")!.textContent).toBe(tags);
});

test("an instance that is gone or damaged says so, and has no settings", async () => {
  await open("pvp");
  expect(problem()).toBe("This instance is not there any more.");
  expect(screen.queryByRole("textbox")).toBeNull();

  await open("broken");
  expect(screen.getAllByRole("alert")[1]!.textContent).toBe("Damaged.");
});

test("a new name is seen at once and saved when the player leaves the field or presses Enter", async () => {
  await open();

  type(" Winter ");
  expect(title()).toBe("Winter");
  fireEvent.change(name(), { target: { value: "Spring" } });
  expect(title()).toBe("Winter");
  fireEvent.keyDown(name(), { key: "Enter" });
  expect(title()).toBe("Spring");

  await waitFor(() => expect(saved[0]!.name).toBe("Spring"));
  expect(asked).toEqual(
    ["Winter", "Spring"].map((data) => ["change_instance", { instance: "survival", change: { type: "name", data } }]),
  );
  // The same name is no change.
  type("Spring");
  expect(asked).toHaveLength(2);
});

test("a name that is refused goes back, and what was changed after it is saved", async () => {
  await open();

  type("");
  choose(size(), "Full screen");

  await waitFor(() => expect(problem()).toBe("Give the instance a name."));
  expect(name().value).toBe("Survival");
  expect(size().textContent).toBe("Full screen");
  expect(saved[0]!.window).toBe("fullScreen");

  // The next change that is saved ends the news.
  type("Winter");
  await waitFor(() => expect(problem()).toBe(""));
});

test("a refusal does not outlast the next save, also when the player comes back before the instance was read again", async () => {
  await open();
  type("");
  await waitFor(() => expect(problem()).toBe("Give the instance a name."));

  readingTakes = 200;
  type("Winter");
  await waitFor(() => expect(saved[0]!.name).toBe("Winter"));
  fireEvent.focus(window);
  await act(() => new Promise((done) => setTimeout(done, 500)));

  expect(title()).toBe("Winter");
  expect(problem()).toBe("");
});

test("why a name was refused stays when the player comes back to the window", async () => {
  await open();
  type("");
  await waitFor(() => expect(problem()).toBe("Give the instance a name."));

  saved = [{ ...saved[0]!, name: "Renamed by hand" }];
  fireEvent.focus(window);
  await waitFor(() => expect(title()).toBe("Renamed by hand"));
  expect(problem()).toBe("Give the instance a name.");
});

test("a name that is still in its field is saved when the screen goes", async () => {
  await open();
  fireEvent.change(name(), { target: { value: "Winter" } });
  cleanup();
  await waitFor(() => expect(saved[0]!.name).toBe("Winter"));

  // With nothing typed there is nothing to save.
  await open();
  cleanup();
  expect(asked).toHaveLength(1);
});

test("a refusal is said on the instance it is about, and on no other", async () => {
  saved.push({ ...saved[0]!, id: "pvp", name: "PvP" });
  render(<InstanceScreen key="survival" id="survival" signIn={signedIn} heading={createRef()} />);
  await waitFor(() => expect(title()).toBe("Survival"));
  type("");
  // The player goes on before the answer is there.
  cleanup();
  await open("pvp");
  await waitFor(() => expect(title()).toBe("PvP"));
  expect(problem()).toBe("");
  cleanup();

  await open();
  await waitFor(() => expect(problem()).toBe("Give the instance a name."));
});

test("the list of the instances waits for a name that is being saved", async () => {
  await open();
  type("Winter");
  cleanup();
  render(<InstancesScreen signIn={signedIn} heading={createRef()} />);

  await screen.findByRole("heading", { level: 2, name: "Winter" });
  expect(screen.queryByRole("heading", { level: 2, name: "Survival" })).toBeNull();
});

test("the size of the game window is the usual one until the player chooses another", async () => {
  await open();

  expect(size().textContent).toBe("As usual: Maximised");
  expect(entriesOf(size())).toEqual([
    "As usual: Maximised",
    "Maximised",
    "1280 x 720",
    "1920 x 1080",
    "Full screen",
  ]);
  choose(size(), "1920 x 1080");
  await waitFor(() => expect(saved[0]!.window).toEqual({ size: { width: 1920, height: 1080 } }));
  choose(size(), "As usual: Maximised");
  await waitFor(() => expect(saved[0]!.window).toBeNull());
});

test("the usual size is the one that the settings of the launcher say", async () => {
  usual = "fullScreen";
  await open();

  expect(size().textContent).toBe("As usual: Full screen");
});

test("a size that the player wrote into the file is shown as it is", async () => {
  saved[0]!.window = { size: { width: 1600, height: 900 } };
  await open();

  expect(size().textContent).toBe("1600 x 900");
});

test("the check of the game files says what it is doing and what came of it", async () => {
  await open();
  const task: Task = {
    id: 7,
    title: "Survival: checking the game files",
    instance: { id: "survival", work: "verify" },
    state: { type: "running" },
    stage: "Checking the files that are there",
    percent: null,
    doneBytes: null,
    totalBytes: null,
    ended: null,
    ending: null,
  };
  const send = (task: Task) => act(() => emit("core-event", { type: "task", data: task }));
  const news = () => [...document.querySelectorAll(".option-news")].at(-1)!;
  expect(news().textContent).toBe("");

  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: /^Check game files/, hidden: true }));
    await Promise.resolve();
  });
  await send({ ...task, percent: 40 });
  const button = screen.getByRole("button", { name: /^Checking 40%\s*Press to see it in the tasks$/, hidden: true });
  const opened = vi.fn();
  window.addEventListener(OPEN_TRAY, opened, { once: true });
  fireEvent.click(button);
  expect(opened).toHaveBeenCalledOnce();
  screen.getByRole("button", { name: "Checking 40%: Survival. Open tasks" });
  expect(news().textContent).toBe("Checking the files that are there");
  // Another task is not the one.
  await send({ ...task, id: 8, instance: null, stage: "Something else" });
  await send({ ...task, state: { type: "finished" }, stage: "Every file is as it should be", ended: 1, ending: 1 });
  expect(button.textContent).toMatch(/^Check game files/);
  expect(news().textContent).toBe("Every file is as it should be");
  await send({ ...task, state: { type: "failed", error: { code: "network", message: "No answer." } } });
  expect(news().textContent).toBe("No answer.");
  expect(news().className).toContain("failed");
  expect(asked).toEqual([["verify_instance", { instance: "survival" }]]);
});

test("the game files can be checked while mods are added, and the check is what the buttons show", async () => {
  await open();
  const task: Task = {
    id: 7,
    title: "Survival: adding Iris",
    instance: { id: "survival", work: "mods", project: "iris" },
    state: { type: "running" },
    stage: "Downloading",
    percent: 62,
    doneBytes: null,
    totalBytes: null,
    ended: null,
    ending: null,
  };
  const send = (task: Task) => act(() => emit("core-event", { type: "task", data: task }));
  await send(task);
  screen.getByRole("button", { name: "Adding mods 62%: Survival. Open tasks" });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: /^Check game files/, hidden: true }));
    await Promise.resolve();
  });
  expect(asked).toEqual([["verify_instance", { instance: "survival" }]]);
  await send({ ...task, id: 6, instance: { id: "survival", work: "verify" }, percent: 40 });
  screen.getByRole("button", { name: "Checking 40%: Survival. Open tasks" });
  screen.getByRole("button", { name: /^Checking 40%\s*Press to see it in the tasks$/, hidden: true });
});

test("the settings say that a preset is applied, once, and a look at them meanwhile loses nothing", async () => {
  setLastApplied({ task: 7, instance: "survival", preset: "heavy" });
  const task: Task = { id: 7, title: "", instance: { id: "survival", work: "apply", project: null }, state: { type: "running" }, stage: "", percent: null, doneBytes: null, totalBytes: null, ended: null, ending: null };
  const send = (task: Task) => act(() => emit("core-event", { type: "task", data: task }));
  await open();
  await send(task);
  cleanup();
  expect(lastApplied()).toBeDefined();

  await open();
  await send(task);
  expect(screen.queryByText("Heavy is applied")).toBeNull();
  await send({ ...task, state: { type: "finished" }, stage: "Heavy is applied", ending: 1 });
  screen.getByText("Heavy is applied");
  cleanup();
  expect(lastApplied()).toBeUndefined();

  // One that failed is a problem. The settings of another instance say nothing of it, and it is not said by that.
  const failed: Task = { ...task, state: { type: "failed", error: { code: "network", message: "No answer." } }, ending: 1 };
  setLastApplied({ task: 7, instance: "another", preset: "heavy" });
  await open();
  await send({ ...failed, instance: { id: "another", work: "apply", project: null } });
  expect(problem()).toBe("");
  cleanup();
  expect(lastApplied()).toBeDefined();
  setLastApplied({ task: 7, instance: "survival", preset: "heavy" });
  await open();
  await send(failed);
  expect(screen.getAllByRole("alert").map((alert) => alert.textContent)).toContain("No answer.");
});

test("Check game files says nothing of a download that Play began", async () => {
  await open();
  const task: Task = {
    id: 7,
    title: "Survival: getting the game",
    instance: { id: "survival", work: "install" },
    state: { type: "running" },
    stage: "",
    percent: 62,
    doneBytes: null,
    totalBytes: null,
    ended: null,
    ending: null,
  };
  await act(() => emit("core-event", { type: "task", data: task }));

  screen.getByRole("button", { name: "Downloading 62%: Survival. Open tasks" });
  const opened = vi.fn();
  window.addEventListener(OPEN_TRAY, opened, { once: true });
  fireEvent.click(screen.getByRole("button", { name: /^Check game files\s*Not while something else is going on\./, hidden: true }));
  expect(opened).toHaveBeenCalledOnce();
  expect(asked).toEqual([]);

  // What is being cancelled is not in the way.
  await act(() => emit("core-event", { type: "task", data: { ...task, state: { type: "cancelling" } } }));
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: /^Check game files\s*Finds and repairs/, hidden: true }));
    await Promise.resolve();
  });
  expect(asked).toEqual([["verify_instance", { instance: "survival" }]]);
});

test("a check of the game files that cannot begin says why", async () => {
  noCheck = { code: "invalidInput", message: "This instance is not there any more." };
  await open();
  fireEvent.click(screen.getByRole("button", { name: /^Check game files/, hidden: true }));

  const news = () => [...document.querySelectorAll(".option-news")].at(-1)!;
  await waitFor(() => expect(news().textContent).toBe("This instance is not there any more."));
  expect(news().className).toContain("failed");

  // The core knows of more than the tasks on the screen.
  noCheck = undefined;
  begun = { type: "inTheWay", data: "delete" };
  fireEvent.click(screen.getByRole("button", { name: /^Check game files/, hidden: true }));
  await waitFor(() => expect(news().textContent).toBe("Something else is going on for this instance. Try again when it is done."));
});

test("Play is there as on the card, with the reason when nobody is signed in", async () => {
  await open("survival", signedOut);
  const play = () => screen.getByRole("button", { name: "Play Survival" });
  expect(play().getAttribute("aria-disabled")).toBe("true");
  expect(document.getElementById(play().getAttribute("aria-describedby")!)!.textContent).toBe(
    "Sign in with your Microsoft account to play.",
  );
});

test("the sign-in knows which tab of the instance it was opened from", async () => {
  window.location.hash = addressOfInstance("survival", "resource-packs");
  await open("survival", signedOut);
  expect(screen.getByRole("link", { name: "Sign in" }).getAttribute("href")).toBe("#/sign-in/survival/resource-packs");
});

test.each([
  ["Vanilla", null, 2, false],
  ["without mods", { kind: "fabric" as const, version: "0.20.1" }, 0, false],
  ["with mods", { kind: "fabric" as const, version: "0.20.1" }, 2, true],
])("after a crash an instance %s leads to its mods when it has some that load", async (_, loader, mods, isThere) => {
  saved = [{ ...saved[0]!, loader, mods }];
  window.location.hash = addressOfInstance("survival", "logs");
  await open();
  const error = { code: "gameFailed", message: "The game ended with an error." };
  const steps = [{ part: "game", text: "Running the game", state: { type: "failed", error } }];
  await act(() => emit("core-event", { type: "launch", data: { instance: "survival", wish: { despiteMods: false, withoutOptions: false, withoutBackup: false }, steps, command: null, hasStarted: true } }));
  await screen.findByText("The game ended with an error.");
  expect(screen.queryByRole("link", { name: "Go to the mods" }) !== null).toBe(isThere);
});

test("a refusal of Play is at the top", async () => {
  await open();
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Play Survival" }));
    await Promise.resolve();
  });
  expect(problem()).toBe("Give the instance a name.");
});

test("More duplicates or deletes the instance, and leads to the others", async () => {
  await open();
  const choose = (entry: string) => {
    fireEvent.click(screen.getByRole("button", { name: "More" }));
    fireEvent.click(screen.getByRole("menuitem", { name: entry }));
  };

  choose("Rename");
  const rename = within(screen.getByRole("dialog", { name: "Rename Survival" }));
  expect(rename.getByRole<HTMLInputElement>("textbox", { name: "Name" }).value).toBe("Survival");
  fireEvent.change(rename.getByRole("textbox"), { target: { value: " Long-term " } });
  fireEvent.click(rename.getByRole("button", { name: "Rename" }));
  await waitFor(() => expect(title()).toBe("Long-term"));
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(async () => {});
  saved = [{ ...saved[0]!, name: "Survival" }];
  fireEvent.focus(window);
  await waitFor(() => expect(title()).toBe("Survival"));
  asked.length = 0;

  choose("Duplicate");
  fireEvent.click(within(screen.getByRole("dialog", { name: "Duplicate Survival" })).getByText("Cancel"));
  expect(screen.queryByRole("dialog")).toBeNull();

  window.location.hash = addressOfInstance("survival");
  choose("Delete");
  await act(async () => {
    fireEvent.click(within(screen.getByRole("dialog", { name: "Delete Survival?" })).getByText("Delete"));
    await Promise.resolve();
  });
  expect(asked).toEqual([["delete_instance", { instance: "survival", typed: "" }]]);
  expect(window.location.hash).toBe("#/instances");
});

test("what was changed by hand is there when the player comes back", async () => {
  await open();
  saved = [{ ...saved[0]!, name: "Renamed by hand" }];
  fireEvent.focus(window);
  await waitFor(() => expect(title()).toBe("Renamed by hand"));
});

test("More opens the logs, which have a tab as long as they are open", async () => {
  await open();

  fireEvent.click(screen.getByRole("button", { name: "More" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Logs" }));

  const logs = await screen.findByRole("link", { name: "Logs" });
  expect(logs.getAttribute("aria-current")).toBe("page");
  expect(window.location.hash).toBe("#/instance/survival/logs");
  await screen.findByText("What the game writes appears here once it starts.");
  expect(screen.queryByRole("textbox")).toBeNull();
  const settings = screen.getByRole("link", { name: "Settings" });
  expect(settings.getAttribute("aria-current")).toBeNull();

  fireEvent.click(settings);
  await screen.findByRole("textbox", { name: "Name" });
  expect(screen.queryByRole("link", { name: "Logs" })).toBeNull();
});

test("while the game starts, the button says so and leads to the logs", async () => {
  await open();
  const launch = { id: 9, title: "Survival: starting", instance: { id: "survival", work: "launch" }, state: { type: "running" },
    stage: "Checking Java", percent: 100, doneBytes: 5, totalBytes: 5, ended: null, ending: null };

  await act(() => emit("core-event", { type: "task", data: launch }));
  fireEvent.click(screen.getByRole("button", { name: "Starting: Survival. Open logs" }));

  expect(window.location.hash).toBe("#/instance/survival/logs");

  // There it leads on to the tasks.
  const opened = vi.fn();
  window.addEventListener(OPEN_TRAY, opened, { once: true });
  fireEvent.click(await screen.findByRole("button", { name: "Starting: Survival. Open tasks" }));
  expect(opened).toHaveBeenCalledOnce();
});

test("a game that runs is stopped after a question", async () => {
  await open();
  const since = Date.now() / 1000 - 65 * 60;
  const game: RunningGame = { instance: "survival", name: "Survival", colour: "violet", since, stopping: false };
  const tell = (games: RunningGame[]) => act(() => emit("core-event", { type: "games", data: games }));
  const pressed = async (name: string) => {
    fireEvent.click(screen.getByRole("button", { name }));
    await act(() => new Promise((done) => setTimeout(done, 5)));
  };
  const button = screen.getByRole("button", { name: "Play Survival" });

  await tell([{ ...game, instance: "pvp" }]);
  expect(button.textContent).toBe("Play");
  await tell([game]);
  const head = document.querySelector(".running-since")!.textContent;
  expect(head).toBe(`Running 1 h 5 min · started ${clock(since)}`);
  // The same button, so that the keyboard stays on it.
  expect(button.textContent).toBe("Stop game");

  await pressed("Stop game");
  const question = screen.getByRole("dialog", { name: "Stop the game of Survival?" });
  within(question).getByText(/^The game ends at once, and what it has not saved yet is lost\./);
  fireEvent.click(within(question).getByRole("button", { name: "Keep playing" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(asked).toEqual([]);

  fireEvent.click(button);
  stopRefusal = "MC Launcher could not stop the game.";
  const stop = async () => {
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop game" }));
    await act(() => new Promise((done) => setTimeout(done, 5)));
  };
  await stop();
  within(screen.getByRole("dialog")).getByText("MC Launcher could not stop the game.");
  stopRefusal = "";
  await stop();
  expect(asked).toEqual(Array(2).fill(["stop_game", { instance: "survival" }]));
  expect(screen.queryByRole("dialog")).toBeNull();

  await tell([{ ...game, stopping: true }]);
  expect(document.querySelector(".running-word")!.textContent).toBe("Stopping");
  fireEvent.click(button);
  expect(screen.queryByRole("dialog")).toBeNull();
  await tell([]);
  expect(button.textContent).toBe("Play");
});

test("the question goes when the game ends by itself", async () => {
  await open();
  const game = { instance: "survival", name: "Survival", colour: "violet", since: 0, stopping: false };
  await act(() => emit("core-event", { type: "games", data: [game] }));
  fireEvent.click(screen.getByRole("button", { name: "Stop game" }));
  screen.getByRole("dialog");

  await act(() => emit("core-event", { type: "games", data: [] }));
  expect(screen.queryByRole("dialog")).toBeNull();
  // An Enter that was meant for the question does not start the game.
  expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 }));
  // And it does not come back with the next game.
  await act(() => emit("core-event", { type: "games", data: [game] }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

const withFabric = (version: string) => {
  saved = [{ ...saved[0]!, loader: { kind: "fabric", version } }];
};
const loader = () => screen.getByRole("combobox", { name: "Fabric Loader" });

test("the version of Fabric is under More options, and another one can be chosen", async () => {
  withFabric("0.20.1");
  await open();

  expect(screen.getByText("Java options, Fabric, its version and a check of the game files")).toBeTruthy();
  expect(loader().closest("details")!.open).toBe(false);
  expect(loader().textContent).toBe("0.20.1, recommended");
  expect(entriesOf(loader())).toEqual(["0.21.0-beta.1", "0.20.1, recommended", "0.19.3"]);

  choose(loader(), "0.19.3");
  expect(loader().textContent).toBe("0.19.3");
  const data = { kind: "fabric", version: "0.19.3" };
  await waitFor(() => expect(asked).toEqual([["change_instance", { instance: "survival", change: { type: "loader", data } }]]));
  await waitFor(() => expect(saved[0]!.loader).toEqual(data));
});

test("an instance without Fabric has no version of it", async () => {
  await open();
  expect(screen.queryByText("Fabric Loader")).toBeNull();
  expect(screen.getByText("Java options, Fabric for mods and a check of the game files")).toBeTruthy();
});

const option = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name}`) });
const newsBelow = (button: HTMLElement) => button.nextElementSibling!.textContent;

test("Fabric is added with one press, and the keyboard stays where it was", async () => {
  await open();
  const button = option("Add Fabric");
  expect(button.textContent).toBe("Add FabricLoads mods. Worlds, settings and packs stay as they are.");
  button.focus();
  fireEvent.click(button);
  fireEvent.click(button);

  await waitFor(() => expect(loader().textContent).toBe("0.20.1, recommended"));
  expect(button.textContent).toMatch(/^Remove Fabric/);
  expect(document.activeElement).toBe(button);
  await waitFor(() => expect(newsBelow(button)).toBe("Fabric was added. Play downloads what is missing."));
  // It stays where it was, and the row of the loader comes below it.
  expect(button.previousElementSibling).toBe(screen.getByRole("link", { name: /^Java options/ }));
  expect(button.compareDocumentPosition(loader())).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  // The second press did nothing.
  expect(asked).toEqual([["add_fabric", { instance: "survival" }]]);
});

test("Fabric is removed after a question that says what happens to the mods and the worlds", async () => {
  withFabric("0.20.1");
  saved = [{ ...saved[0]!, mods: 3, worlds: 1 }];
  await open();
  expect(option("Remove Fabric").textContent).toBe("Remove FabricMakes the instance Vanilla. Its mods do not load without Fabric.");
  fireEvent.click(option("Remove Fabric"));
  const question = () => within(screen.getByRole("dialog", { name: "Remove Fabric from Survival?" }));
  question().getByText("Its 3 mods stay in the folder but do not load without Fabric. Add Fabric again and they are back.");
  question().getByText("A world loses the blocks and items of mods when you play it without them.");
  fireEvent.click(question().getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(asked).toEqual([]);

  fireEvent.click(option("Remove Fabric"));
  fireEvent.click(question().getByRole("button", { name: "Remove Fabric" }));
  expect(question().getByRole("status").textContent).toBe("Removing Fabric.");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(asked).toEqual([["change_instance", { instance: "survival", change: { type: "loader", data: null } }]]));
  // Afterwards it still says why they do not load.
  const button = option("Add Fabric");
  expect(button.textContent).toBe("Add Fabric3 mods in this instance do not load without it.");
  expect(newsBelow(button)).toBe("Fabric was removed.");
  expect(screen.queryByText("Fabric Loader")).toBeNull();
  // It can be added again.
  fireEvent.click(button);
  await waitFor(() => expect(saved[0]!.loader).toEqual({ kind: "fabric", version: "0.20.1" }));
});

test("without mods Fabric goes without a question, and without worlds the question does not speak of them", async () => {
  withFabric("0.20.1");
  saved = [{ ...saved[0]!, mods: 0, worlds: 2 }];
  await open();
  expect(option("Remove Fabric").textContent).toBe("Remove FabricMakes the instance Vanilla. Worlds, settings and packs stay as they are.");
  fireEvent.click(option("Remove Fabric"));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(saved[0]!.loader).toBeNull());
  cleanup();

  withFabric("0.20.1");
  saved = [{ ...saved[0]!, mods: 1, worlds: 0 }];
  await open();
  fireEvent.click(option("Remove Fabric"));
  screen.getByText("Its 1 mod stays in the folder but does not load without Fabric. Add Fabric again and it is back.");
  expect(screen.queryByText(/^A world loses/)).toBeNull();
});

test("Add Fabric cannot be pressed where Fabric does not support the game", async () => {
  fabric = { support: { type: "notSupported" }, problem: null };
  await open();
  const button = option("Add Fabric");
  expect(button.textContent).toBe("Add FabricFabric does not support 26.4.1.");
  expect(button.getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(button);
  await open();
  expect(asked).toEqual([]);
});

test("without an answer of Fabric nothing is added, until it answers", async () => {
  const known = fabric;
  fabric = { code: "network", message: "MC Launcher cannot reach Fabric." };
  await open();
  const button = option("Add Fabric");
  fireEvent.click(button);
  expect(button.textContent).toBe("Add FabricAsking Fabric about 26.4.1.");
  await waitFor(() => expect(newsBelow(button)).toBe("MC Launcher cannot reach Fabric."));
  expect(saved[0]!.loader).toBeNull();

  fabric = known;
  fireEvent.click(button);
  await waitFor(() => expect(saved[0]!.loader).toEqual({ kind: "fabric", version: "0.20.1" }));
  // Nothing is left of the reason.
  await waitFor(() => expect(newsBelow(button)).toBe("Fabric was added. Play downloads what is missing."));
  expect(button.nextElementSibling!.className).toBe("option-news");
});

test("an old list of Fabric without the game is no reason to say that Fabric does not support it", async () => {
  fabric = { support: { type: "notSupported" }, problem: { code: "network", message: "MC Launcher cannot reach Fabric." } };
  await open();
  const button = option("Add Fabric");
  expect(button.getAttribute("aria-disabled")).toBe("false");
  fireEvent.click(button);
  await waitFor(() => expect(newsBelow(button)).toBe("MC Launcher cannot reach Fabric."));
  expect(screen.queryByText("Fabric does not support 26.4.1.")).toBeNull();
  expect(saved[0]!.loader).toBeNull();
});

test("Fabric that could not be added is not said to be there", async () => {
  isReadOnly = true;
  await open();
  const button = option("Add Fabric");
  fireEvent.click(button);
  await waitFor(() => expect(newsBelow(button)).toBe(notSaved.message));
  expect(button.nextElementSibling!.className).toBe("option-news option-failed");
  expect(button.textContent).toMatch(/^Add Fabric/);
  expect(screen.queryByText("Fabric Loader")).toBeNull();
  // It is said once, where it was asked for.
  expect(screen.getAllByText(notSaved.message)).toHaveLength(1);
});

test("Fabric that could not be removed is said in the question, and without one below the button", async () => {
  withFabric("0.20.1");
  saved = [{ ...saved[0]!, mods: 1 }];
  isReadOnly = true;
  await open();
  const button = option("Remove Fabric");
  fireEvent.click(button);
  const question = within(screen.getByRole("dialog"));
  fireEvent.click(question.getByRole("button", { name: "Remove Fabric" }));
  await waitFor(() => expect(question.getByRole("alert").textContent).toBe(notSaved.message));
  expect(newsBelow(button)).toBe("");
  fireEvent.click(question.getByRole("button", { name: "Cancel" }));
  expect(newsBelow(button)).toBe("");
  expect(loader().textContent).toBe("0.20.1, recommended");
  cleanup();

  saved = [{ ...saved[0]!, mods: 0 }];
  await open();
  fireEvent.click(option("Remove Fabric"));
  await waitFor(() => expect(newsBelow(option("Remove Fabric"))).toBe(notSaved.message));
  expect(loader().textContent).toBe("0.20.1, recommended");
});

test("a loader that is too old for a mod says for which, until it is new enough", async () => {
  withFabric("0.20.1");
  asking = [["Lamps", "0.20.0"]];
  await open();
  const row = () => loader().closest(".row")!;
  const warning = () => within(row() as HTMLElement).getByRole("alert").textContent;
  expect(warning()).toBe("");

  choose(loader(), "0.19.3");
  await waitFor(() => expect(warning()).toBe("Lamps needs Fabric Loader 0.20.0 or newer."));
  choose(loader(), "0.20.1, recommended");
  await waitFor(() => expect(warning()).toBe(""));

  asking = [["Capes", "0.20.0"], ["Lamps", "0.20.1"]];
  choose(loader(), "0.19.3");
  await waitFor(() => expect(warning()).toBe("2 mods need Fabric Loader 0.20.1 or newer: Capes, Lamps."));
  asking = ["Capes", "Lamps", "Maps", "Zoom"].map((name) => [name, "0.20.0"]);
  act(() => void window.dispatchEvent(new Event("focus")));
  await waitFor(() => expect(warning()).toBe("4 mods need Fabric Loader 0.20.0 or newer, such as Capes, Lamps, Maps."));
});

test("without an answer of Fabric the version of the instance is there alone, until it is asked again", async () => {
  withFabric("0.18.0");
  const known = fabric;
  fabric = { code: "network", message: "MC Launcher cannot reach Fabric." };
  await open();
  const line = screen.getByText("MC Launcher cannot reach Fabric.");
  expect(line.role).toBe("status");
  expect(entriesOf(loader())).toEqual(["0.18.0"]);

  fabric = known;
  fireEvent.click(within(line.closest<HTMLElement>(".row")!).getByRole("button", { name: "Try again" }));
  // The button goes away, and the keyboard is where the answer comes.
  expect(document.activeElement).toBe(line);
  expect(line.textContent).toBe("Asking Fabric which versions there are.");
  await waitFor(() => expect(line.textContent).toBe(""));
  expect(entriesOf(loader())).toHaveLength(4);
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
});

test("when Fabric does not support the game any more, the version of the instance is there alone", async () => {
  withFabric("0.18.0");
  fabric = { support: { type: "notSupported" }, problem: null };
  await open();
  expect(entriesOf(loader())).toEqual(["0.18.0"]);
});

test("a version that Fabric names no more stays the one of the instance", async () => {
  withFabric("0.18.0");
  await open();
  expect(loader().textContent).toBe("0.18.0");
  expect(entriesOf(loader())).toEqual(["0.18.0", "0.21.0-beta.1", "0.20.1, recommended", "0.19.3"]);
});

test("the memory comes from the settings until the slider sets it, and can go back to them", async () => {
  await open();
  const part = within(screen.getByRole("region", { name: "Memory for the game" }));
  const slider = part.getByRole<HTMLInputElement>("slider");
  const move = (to: number) => {
    fireEvent.input(slider, { target: { value: String(to) } });
    fireEvent.change(slider);
  };
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  part.getByText("As usual");
  expect(part.queryByRole("button")).toBeNull();
  expect(part.getByRole("status").textContent).toBe("");

  // What is left follows the slider while it is dragged.
  fireEvent.input(slider, { target: { value: "5120" } });
  part.getByText(/^This computer has 16 GB, so 11 GB are left/);
  move(6144);
  part.getByText("This computer has 16 GB, so 10 GB are left for Windows and other programs. With mods, 4 to 8 GB is usual.");
  part.getByText("Set for this instance");
  await waitFor(() => expect(saved[0]!.java).toEqual({ memoryMb: 6144 }));

  // More than the computer can spare, and less than the game needs.
  move(12288);
  expect(part.getByRole("status").textContent).toBe("");
  move(12800);
  expect(part.getByRole("status").textContent).toMatch(/^This leaves little/);
  move(1024);
  expect(part.getByRole("status").textContent).toBe("");
  move(512);
  expect(part.getByRole("status").textContent).toMatch(/^The game needs about 1 GB\./);

  // Moved away and back to where it was, which the page does not call a change.
  await waitFor(() => expect(saved[0]!.java).toEqual({ memoryMb: 512 }));
  fireEvent.input(slider, { target: { value: "9216" } });
  fireEvent.input(slider, { target: { value: "512" } });

  fireEvent.click(part.getByRole("button", { name: "Back to the usual 4 GB" }));
  // The button is gone, and the keyboard is on the slider.
  expect(document.activeElement).toBe(slider);
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  await waitFor(() => expect(saved[0]!.java).toEqual({ memoryMb: null }));
  expect(part.queryByRole("button")).toBeNull();
});

test("the memory of a preset is named as such, and is the one to go back to", async () => {
  presetMemory = 6144;
  await open();
  const part = within(screen.getByRole("region", { name: "Memory for the game" }));
  part.getByText("From the preset");
  const slider = part.getByRole<HTMLInputElement>("slider");
  fireEvent.input(slider, { target: { value: "2048" } });
  fireEvent.change(slider);
  fireEvent.click(await part.findByRole("button", { name: "Back to the preset's 6 GB" }));
  expect(slider.getAttribute("aria-valuetext")).toBe("6 GB");
  await waitFor(() => expect(saved[0]!.java).toEqual({ memoryMb: null }));
});

test("a player who leaves a Vanilla instance is not taken back to its settings", async () => {
  await open();
  fireEvent.click(screen.getByRole("button", { name: "More" }));
  // The screen is drawn again before the window has heard of the new address.
  act(() => {
    window.location.hash = "#/instances";
    fireEvent.click(screen.getByRole("menuitem", { name: "Duplicate" }));
  });
  expect(window.location.hash).toBe("#/instances");
});

test("a Vanilla instance has resource packs too, and its tab says how many", async () => {
  saved = [{ ...saved[0]!, resourcePacks: 1234 }];
  await open();

  const tab = screen.getByRole("link", { name: "Resource packs 1,234" });
  fireEvent.click(tab);

  await screen.findByRole("region", { name: "Resource packs" });
  expect(window.location.hash).toBe("#/instance/survival/resource-packs");
  expect(tab.getAttribute("aria-current")).toBe("page");
});

test("the shader packs have a tab of their own", async () => {
  saved = [{ ...saved[0]!, resourcePacks: 2, shaderPacks: 3 }];
  window.location.hash = addressOfInstance("survival", "resource-packs");
  await open();
  await screen.findByRole("region", { name: "Resource packs" });

  fireEvent.click(screen.getByRole("link", { name: "Shader packs 3" }));

  await screen.findByRole("region", { name: "Shader packs" });
  expect(screen.queryByRole("region", { name: "Resource packs" })).toBeNull();
});

test("the Worlds tab says how many there are and has a table of them", async () => {
  saved = [{ ...saved[0]!, worlds: 3 }];
  window.location.hash = addressOfInstance("survival", "worlds");
  await open();
  const tab = screen.getByRole("link", { name: /Worlds/ });
  expect([tab.textContent, tab.getAttribute("aria-current")]).toEqual(["Worlds 3", "page"]);
  within(await screen.findByRole("region", { name: "Worlds" })).getByRole("rowheader", { name: /Oakridge/ });
});

test("the Worlds tab looks again when a game ends", async () => {
  window.location.hash = addressOfInstance("survival", "worlds");
  await open();
  await screen.findByRole("region", { name: "Worlds" });
  const games = (data: unknown[]) => act(() => emit("core-event", { type: "games", data }));
  await games([{ instance: "survival", name: "Survival", colour: "violet", since: 5, stopping: false }]);
  const before = worldsAsked;
  await games([]);
  await waitFor(() => expect(worldsAsked).toBe(before + 1));
});

test("an instance with Fabric opens with its mods, and a Vanilla one with its settings", async () => {
  window.location.hash = addressOfInstance("survival");
  await open();
  expect(screen.getByRole("link", { name: "Mods" }).getAttribute("aria-current")).toBeNull();
  expect(screen.getByRole("link", { name: "Settings" }).getAttribute("aria-current")).toBe("page");
  expect(name().value).toBe("Survival");
  // The address says it as well, so adding Fabric there does not take the player to the mods.
  await waitFor(() => expect(window.location.hash).toBe("#/instance/survival/settings"));
  saved = [{ ...saved[0]!, loader: { kind: "fabric", version: "0.20.1" } }];
  fireEvent.focus(window);
  await waitFor(() => expect(document.querySelector(".screen-head .instance-tags")!.textContent).toBe("26.4.1 Fabric"));
  expect(name().value).toBe("Survival");
  cleanup();
  window.location.hash = addressOfInstance("survival");

  saved = [{ ...saved[0]!, loader: { kind: "fabric", version: "0.20.1" } }];
  await open();
  const tabs = within(screen.getByRole("navigation", { name: "Parts of this instance" }));
  expect(tabs.getAllByRole("link").map((tab) => tab.textContent)).toEqual(["Mods", "Resource packs", "Shader packs", "Worlds", "Settings"]);
  await screen.findByRole("link", { name: "Add mods" });
  fireEvent.click(tabs.getByRole("link", { name: "Settings" }));
  await waitFor(() => expect(name().value).toBe("Survival"));
  fireEvent.click(tabs.getByRole("link", { name: "Mods" }));
  await screen.findByRole("link", { name: "Add mods" });
  expect(window.location.hash).toBe("#/instance/survival/mods");
  expect(tabs.getByRole("link", { name: "Mods" }).getAttribute("aria-current")).toBe("page");
  expect(tabs.getByRole("link", { name: "Settings" }).getAttribute("aria-current")).toBeNull();
  // Without any there is one sentence and one button.
  await screen.findByText("No mods yet. They change how the game looks and plays, or add things to it.");
  expect(screen.getByRole("link", { name: "Add mods" }).getAttribute("href")).toBe("#/add-mods/survival");
  // The tab says how many there are.
  saved = [{ ...saved[0]!, mods: 14 }];
  fireEvent.focus(window);
  await tabs.findByRole("link", { name: "Mods 14" });
});

/** Opens the Mods tab of the instance, which is Vanilla. */
const openMods = async (mods = 0) => {
  saved = [{ ...saved[0]!, mods }];
  window.location.hash = addressOfInstance("survival", "mods");
  await open();
};

test("the Mods tab of a Vanilla instance adds Fabric with one press, and goes on to the mods", async () => {
  await openMods();
  screen.getByRole("heading", { name: "No mods yet" });
  screen.getByText(/^Mods need Fabric, a small add-on that loads them\. MC Launcher adds it to this instance in one step\./);
  const add = screen.getByRole("button", { name: "Add Fabric and choose mods" });
  // A preset brings Fabric along.
  expect((await screen.findByRole("link", { name: "Apply a preset" })).getAttribute("href")).toBe("#/apply-to-instance/survival");
  fireEvent.click(add);
  fireEvent.click(add);
  expect(add.textContent).toBe("Adding Fabric");
  expect(screen.queryByRole("link", { name: "Apply a preset" })).toBeNull();
  await waitFor(() => expect(window.location.hash).toBe("#/add-mods/survival"));
  expect(asked).toEqual([["add_fabric", { instance: "survival" }]]);
  expect(saved[0]!.loader).toEqual({ kind: "fabric", version: "0.20.1" });
});

test("the Mods tab of a Vanilla instance says that a preset is on its way, and why it failed", async () => {
  await openMods();
  await screen.findByRole("link", { name: "Apply a preset" });
  cleanup();
  setLastApplied({ task: 9, instance: "survival", preset: "mine" });
  onTestFinished(() => setLastApplied(undefined));
  await openMods();
  const applying: Task = { id: 9, title: "Survival: applying Lights", instance: { id: "survival", work: "apply", project: null }, state: { type: "running" }, stage: "", percent: 10, doneBytes: null, totalBytes: null, ended: null, ending: null, made: null };
  const send = (more: Partial<Task> = {}) => act(() => emit("core-event", { type: "task", data: { ...applying, ...more } }));
  await send();
  screen.getByText("The preset is on its way.");
  expect(screen.queryByRole("button", { name: "Add Fabric and choose mods" })).toBeNull();

  await send({ state: { type: "failed", error: { code: "network", message: "Modrinth is busy." } }, ending: 1 });
  screen.getByText("Modrinth is busy.");
  screen.getByRole("button", { name: "Add Fabric and choose mods" });
});

test("mods that were there before Fabric are in the tab after it, which has the keyboard", async () => {
  await openMods(2);
  screen.getByRole("heading", { name: "2 mods do not load" });
  const add = screen.getByRole("button", { name: "Add Fabric" });
  add.focus();
  fireEvent.click(add);
  await screen.findByRole("button", { name: "More for Mods" });
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
  expect(window.location.hash).toBe("#/instance/survival/mods");

  // The tab does not take it again when it is opened later.
  act(() => void (window.location.hash = addressOfInstance("survival", "settings")));
  await waitFor(name);
  expect(document.activeElement).toBe(document.body);
  act(() => void (window.location.hash = addressOfInstance("survival", "mods")));
  await screen.findByRole("button", { name: "More for Mods" });
  expect(document.activeElement).toBe(document.body);
});

test("a question that is open when Fabric is there stays open", async () => {
  await openMods();
  fireEvent.click(screen.getByRole("button", { name: "Add Fabric and choose mods" }));
  fireEvent.click(screen.getByRole("button", { name: "More" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Duplicate" }));
  await screen.findByRole("link", { name: "Add mods" });
  screen.getByRole("dialog");
  expect(window.location.hash).toBe("#/instance/survival/mods");
});

test("so does the question whether a game is stopped", async () => {
  await openMods();
  await act(() => emit("core-event", { type: "games", data: [{ instance: "survival", name: "Survival", colour: "violet", since: 0, stopping: false }] }));
  fireEvent.click(screen.getByRole("button", { name: "Add Fabric and choose mods" }));
  fireEvent.click(screen.getByRole("button", { name: "Stop game" }));
  await screen.findByRole("link", { name: "Add mods" });
  screen.getByRole("dialog", { name: "Stop the game of Survival?" });
  expect(window.location.hash).toBe("#/instance/survival/mods");
});

test("the Mods tab says why Fabric was not added, and it can be tried again", async () => {
  const known = fabric;
  fabric = { code: "network", message: "MC Launcher cannot reach Fabric." };
  await openMods();
  const add = screen.getByRole("button", { name: "Add Fabric and choose mods" });
  add.focus();
  fireEvent.click(add);
  await screen.findByText("MC Launcher cannot reach Fabric.");
  expect(document.activeElement).toBe(add);
  expect(window.location.hash).toBe("#/instance/survival/mods");
  fabric = known;
  fireEvent.click(add);
  await waitFor(() => expect(window.location.hash).toBe("#/add-mods/survival"));
});

test("where Fabric does not support the game, the way to mods is a new instance", async () => {
  fabric = { support: { type: "notSupported" }, problem: null };
  await openMods();
  await screen.findByText(/Fabric does not support 26\.4\.1\./);
  expect(screen.queryByRole("button", { name: /Fabric/ })).toBeNull();
  expect(screen.getByRole("link", { name: "New instance with mods" }).getAttribute("href")).toBe("#/new-instance/modded");
});

test("a player who goes to another tab while Fabric is added stays there, and hears when it was refused", async () => {
  await openMods();
  fireEvent.click(screen.getByRole("button", { name: "Add Fabric and choose mods" }));
  act(() => void (window.location.hash = addressOfInstance("survival", "settings")));
  await waitFor(() => expect(saved[0]!.loader).not.toBeNull());
  await waitFor(() => expect(option("Remove Fabric")).toBeTruthy());
  expect(window.location.hash).toBe("#/instance/survival/settings");

  // The other way round: from the settings to the mods.
  saved = [{ ...saved[0]!, loader: null }];
  fireEvent.focus(window);
  await waitFor(() => expect(option("Add Fabric")).toBeTruthy());
  isReadOnly = true;
  fireEvent.click(option("Add Fabric"));
  act(() => void (window.location.hash = addressOfInstance("survival", "mods")));
  await screen.findByText(notSaved.message);
  screen.getByRole("button", { name: "Add Fabric and choose mods" });
});
