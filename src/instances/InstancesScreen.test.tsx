import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, onTestFinished, test, vi } from "vitest";
import type { CoreError, Instance, Instances, InstanceWork, Layout, RunningGame, SettingChange, SignIn, Task, WorldNames } from "../core/bindings";
import { OPEN_TRAY } from "../tasks/going";
import { InstancesScreen } from "./InstancesScreen";
import { forgetModUpdates, tellModUpdates } from "./useModUpdates";
import { setLastCopy } from "./lastCopy";

const instance = (id: string, name: string, version: string, more: Partial<Instance> = {}): Instance => ({
  id,
  name,
  game: { version, type: "release" },
  loader: null,
  worlds: 0,
  mods: 0,
  resourcePacks: 0, shaderPacks: 0, packInGame: false,
  lastPlayed: null,
  java: {},
  installed: true,
  colour: "green",
  presets: [],
  modpack: false,
  ...more,
});
const survival = instance("survival", "Survival", "26.4.1");
const pvp = instance("pvp-1-8-9", "PvP 1.8.9", "1.8.9");
const performance = instance("performance", "Fabric Performance", "26.4.1", {
  loader: { kind: "fabric", version: "0.20.1" },
  mods: 14,
  resourcePacks: 0, shaderPacks: 0, packInGame: false,
  worlds: 3,
});
const signedIn: SignIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };
const signedOut: SignIn = { type: "signedOut", problem: null, failed: null };
const none: Instances = { all: [], unusable: [] };
const task: Task = {
  id: 1,
  title: "Survival: getting the game",
  instance: { id: "survival", work: "install" },
  state: { type: "running" },
  stage: "",
  percent: 5,
  doneBytes: null,
  totalBytes: null,
  ended: null,
  ending: null,
};

/** Who plays, which instances they pressed Play on, and what the core answers in place of playing. */
let player: SignIn | undefined;
const played: string[] = [];
let refusal: CoreError | undefined;
/** How the settings say that the instances are shown, and whether another way can be kept. */
let layout: Layout;
let isKept: boolean;
/** Whether the search looks at the worlds, what they are called, and how often the core was asked for that. */
let searchesWorlds: boolean;
let worldNames: Promise<WorldNames[]>;
let asksForWorlds: number;
/** Which mods have an update, by the ID of the instance, and which instances were asked about. */
let updates: Record<string, { newer: string[]; left: string[] } | CoreError>;
let asksForUpdates: string[];
/** The answer about them comes after this. */
let updatesCome: Promise<void> | undefined;
beforeEach(() => {
  layout = "cards";
  isKept = true;
  searchesWorlds = true;
  worldNames = Promise.resolve([]);
  asksForWorlds = 0;
  updates = {};
  asksForUpdates = [];
  updatesCome = undefined;
  forgetModUpdates();
  player = signedIn;
  refusal = undefined;
});

/** The instances whose folders were opened. */
const shownFolders: string[] = [];
/** The instances whose games were stopped. */
const stopped: string[] = [];
const heading = createRef<HTMLHeadingElement>();

/** For what holds in both layouts. */
const inBoth = test.for(["cards", "list"] as const);

/** Draws the screen of a core that finds these instances, one answer after the other. */
async function open(...answers: (Instances | Promise<Instances> | Error)[]) {
  let asked = 0;
  played.length = 0;
  stopped.length = 0;
  shownFolders.length = 0;
  heading.current = null;
  mockIPC(async (command, args) => {
    if (command === "tasks" || command === "running_games") return [];
    if (command === "show_instance_folder") {
      shownFolders.push((args as { instance: string }).instance);
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (refusal) throw refusal;
      return null;
    }
    if (command === "stop_game") {
      stopped.push((args as { instance: string }).instance);
      return null;
    }
    if (command === "play") {
      played.push((args as { instance: string }).instance);
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (refusal) throw refusal;
      return { type: "task", data: 1 };
    }
    if (command === "settings") return { settings: { whenGameStarts: "keepOpen", java: {}, layout, searchWorldNames: searchesWorlds }, problem: null };
    if (command === "mod_updates") {
      const { instance } = args as { instance: string };
      asksForUpdates.push(instance);
      await updatesCome;
      const answer = updates[instance] ?? { newer: [], left: [] };
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if ("code" in answer) throw answer;
      return { ...answer, known: [], unknown: [], joined: false };
    }
    if (command === "world_names") {
      asksForWorlds++;
      return worldNames;
    }
    if (command === "change_setting") {
      const { change } = args as { change: SettingChange };
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (!isKept) throw { code: "storage", message: "The setting was not saved." };
      if (change.type === "layout") layout = change.data;
    }
    if (command !== "instances") return null;
    const answer = await answers[Math.min(asked++, answers.length - 1)];
    if (!(answer instanceof Error)) return answer;
    return Promise.reject(Object.assign(answer, { code: "storage" }));
  }, { shouldMockEvents: true });
  render(<InstancesScreen signIn={player} heading={heading} />);
  // The screen asks once it hears the events.
  await act(() => new Promise((done) => setTimeout(done)));
}

inBoth("an instance says how many of its mods have an update, and Modrinth is not asked each time", async (of) => {
  layout = of;
  const other = instance("other", "Other", "1.21.11", { loader: { kind: "fabric", version: "0.20.1" }, mods: 2 });
  const empty = instance("empty", "Empty", "1.21.11", { loader: { kind: "fabric", version: "0.20.1" } });
  updates = { performance: { newer: ["a", "b", "c"], left: ["c"] } };
  await open({ all: [performance, survival, other, empty], unusable: [] });
  // One that did not fit the others is not offered, and nobody asks about instances without mods.
  expect(screen.getAllByText("2 updates")).toHaveLength(1);
  expect(asksForUpdates).toEqual(["performance", "other"]);
  cleanup();

  await open({ all: [performance, survival, { ...other, mods: 3 }, empty], unusable: [] });
  screen.getByText("2 updates");
  expect(asksForUpdates).toEqual(["performance", "other", "other"]);
});

const ended = (id: string, ending: number) =>
  act(async () => {
    await emit("core-event", { type: "task", data: { ...task, id: ending, instance: { id, work: "updateMods" }, state: { type: "finished" }, ending } });
    await new Promise((done) => setTimeout(done));
  });

inBoth("what is said about updates is about the mods that are there now: %s", async (of) => {
  layout = of;
  updates = { performance: { newer: ["a", "b"], left: [] } };
  await open({ all: [performance, survival], unusable: [] });
  screen.getByText("2 updates");

  // Another instance has nothing to do with it.
  await ended("survival", 1);
  expect(asksForUpdates).toEqual(["performance"]);
  // After an update they are others, also when nobody can say anything about them.
  updates = { performance: { code: "network", message: "Modrinth cannot be reached." } };
  await ended("performance", 2);
  expect(asksForUpdates).toEqual(["performance", "performance"]);
  expect(screen.queryByText("2 updates")).toBeNull();
  updates = { performance: { newer: ["b"], left: [] } };
  await ended("performance", 3);
  screen.getByText("1 update");
  cleanup();

  // Without any mod there is nothing to update.
  await open({ all: [{ ...performance, mods: 0 }], unusable: [] });
  expect(screen.queryByText("1 update")).toBeNull();
});

test("the cards say what the tab Mods has been told", async () => {
  await open({ all: [performance], unusable: [] });
  expect(screen.queryByText(/ updates?$/)).toBeNull();
  cleanup();
  tellModUpdates("performance", { newer: ["a", "b"], left: ["b"], known: [], unknown: [], joined: false });
  await open({ all: [performance], unusable: [] });
  screen.getByText("1 update");
  expect(asksForUpdates).toEqual(["performance"]);
});

test("whoever leaves before the answer and comes back does not have the mods read twice", async () => {
  let answer = () => {};
  updatesCome = new Promise((done) => (answer = done));
  updates = { performance: { newer: ["a"], left: [] } };
  await open({ all: [performance], unusable: [] });
  cleanup();
  await open({ all: [performance], unusable: [] });
  await act(async () => {
    answer();
    await new Promise((done) => setTimeout(done));
  });
  screen.getByText("1 update");
  expect(asksForUpdates).toEqual(["performance"]);
});

test("without a connection nothing is said about updates, and the next instance is not asked about", async () => {
  updates = { performance: { code: "network", message: "Modrinth cannot be reached." } };
  await open({ all: [performance, { ...performance, id: "other", name: "Other" }], unusable: [] });
  expect(asksForUpdates).toEqual(["performance"]);
  expect(screen.queryByText(/update|Modrinth/)).toBeNull();
});

const copying = (more: Partial<Task> = {}): Task => ({ ...task, id: 9, title: "Survival: making a copy", instance: null, made: null, ...more });
const isMade = (more: Partial<Task> = {}) => act(() => emit("core-event", { type: "task", data: copying({ state: { type: "finished" }, made: "copy", ...more }) }));

test("the copy that the player has asked for opens once it is made", async () => {
  onTestFinished(() => window.history.replaceState(null, "", "/"));
  window.location.hash = "#/instances";
  setLastCopy(9);
  await open({ all: [survival, pvp], unusable: [] });
  await act(() => emit("core-event", { type: "task", data: copying() }));
  await isMade({ id: 8, made: "other" });
  expect(window.location.hash).toBe("#/instances");
  await isMade();
  expect(window.location.hash).toBe("#/instance/copy");
  cleanup();

  // Only once, and not for whoever does something else meanwhile.
  window.location.hash = "#/instances";
  await open({ all: [survival, pvp], unusable: [] });
  await isMade();
  expect(window.location.hash).toBe("#/instances");
  cleanup();
  setLastCopy(9);
  await open({ all: [survival, pvp], unusable: [] });
  await act(() => emit("core-event", { type: "task", data: copying() }));
  fireEvent.pointerDown(screen.getByRole("button", { name: "Play PvP 1.8.9" }));
  await isMade();
  expect(window.location.hash).toBe("#/instances");
});

const cards = () => screen.getAllByRole("listitem");
const play = (name: string) => screen.getByRole("button", { name: `Play ${name}` });
const press = (button: HTMLElement) =>
  act(async () => {
    fireEvent.click(button);
    await Promise.resolve();
  });
const names = () => screen.queryAllByRole("heading", { level: 2 }).map((name) => name.textContent);
const newInstance = () => screen.getByRole("link", { name: "New instance" });
const comeBack = () =>
  act(async () => {
    fireEvent.focus(window);
    await Promise.resolve();
  });

test("each instance has a card with what it is, what is in it and how it stands", async () => {
  const today = Date.now() / 1000;
  const snapshot = { version: "26.4.1-rc-4", type: "snapshot" as const };
  await open({
    all: [
      { ...performance, lastPlayed: today },
      { ...pvp, worlds: 1 },
      { ...survival, installed: false },
      instance("testing", "Testing", "", { game: snapshot, installed: false, worlds: 2 }),
      { ...performance, id: "old", name: "Old", mods: 1, worlds: 0, game: { version: "b1.8.1", type: "old" } },
      { ...performance, id: "none", name: "No mods yet", mods: 0 },
    ],
    unusable: [],
  });

  const lines = (card: HTMLElement) => [...card.querySelectorAll("p")].map((line) => line.textContent);
  expect(cards().map((card) => card.querySelector(".instance-tags")!.textContent)).toEqual([
    "26.4.1 Fabric",
    "1.8.9 Vanilla",
    "26.4.1 Vanilla",
    "26.4.1-rc-4 Vanilla",
    "b1.8.1 Fabric",
    "26.4.1 Fabric",
  ]);
  expect(cards().map(lines)).toEqual([
    ["14 mods · 3 worlds", "Played today"],
    ["1 world", "Ready to play"],
    ["Not installed yet", "Play downloads it first"],
    ["Snapshot · Not installed yet · 2 worlds", "Play downloads it first"],
    ["Old version · 1 mod · No worlds", "Ready to play"],
    ["No mods · 3 worlds", "Ready to play"],
  ]);
  // The filter counts them, and no other line does.
  screen.getByRole("button", { name: "All 6" });
  expect(screen.queryByText(/6 instances/)).toBeNull();
  // Play is the filled button of this screen, so this one is not.
  expect(newInstance().className).toBe("button");
});

test("without an instance the one button is the main action", async () => {
  await open(none);

  expect(screen.queryByRole("list")).toBeNull();
  screen.getByText(/^You have no instance yet\./);
  expect(newInstance().className).toContain("button-primary");
});

test("an instance that was deleted by hand is gone when the player comes back", async () => {
  await open({ all: [pvp, survival], unusable: [] }, { all: [survival], unusable: [] }, none);
  expect(names()).toEqual(["PvP 1.8.9", "Survival"]);

  await comeBack();
  expect(names()).toEqual(["Survival"]);

  await comeBack();
  expect(names()).toEqual([]);
  screen.getByText(/^You have no instance yet\./);
});

test("a late answer does not take the place of a newer one", async () => {
  let answer: (found: Instances) => void = () => undefined;
  const late = new Promise<Instances>((done) => (answer = done));
  await open(late, { all: [survival], unusable: [] });
  // Nobody waits for the list to begin a new one.
  screen.getByRole("link", { name: "New instance" });
  await comeBack();

  await act(async () => {
    answer(none);
    await late;
  });

  expect(names()).toEqual(["Survival"]);
});

test("a folder that cannot be used says so and is never hidden", async () => {
  const problem = { code: "damagedFile" as const, message: "The file instance.json is damaged." };
  await open({ all: [], unusable: [{ id: "old-worlds", worlds: 0, problem }] });

  expect(names()).toEqual(["old-worlds"]);
  screen.getByText("The file instance.json is damaged.");
  expect(screen.queryByText(/^You have no instance yet\./)).toBeNull();
});

inBoth("the folder of an instance that cannot be used opens with a button: %s", async (way) => {
  layout = way;
  const problem = { code: "damagedFile" as const, message: "The file instance.json is damaged." };
  await open({ all: [], unusable: [{ id: "old-worlds", worlds: 0, problem }] });

  const button = screen.getByRole("button", { name: "Open folder of old-worlds" });
  await press(button);
  expect(shownFolders).toEqual(["old-worlds"]);
  refusal = { code: "unavailable", message: "The folder could not be opened. Try again." };
  await press(button);
  screen.getByText(refusal.message);
  refusal = undefined;
  await press(button);
  expect(screen.queryByText(/could not be opened/)).toBeNull();
});

inBoth("the one that was just made is in view and has the keyboard, once: %s", async (way) => {
  layout = way;
  window.location.hash = "#/instances/pvp-1-8-9";
  onTestFinished(() => window.history.replaceState(null, "", "/"));
  const scrolled = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  await open({ all: [performance, pvp, survival], unusable: [] });

  expect(document.activeElement).toBe(screen.getByRole("link", { name: "PvP 1.8.9" }));
  expect(scrolled.mock.contexts).toEqual([cards()[1]]);
  // The player goes on, and a later look at the folders leaves the keyboard where it is.
  play("Survival").focus();
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
    await new Promise((done) => setTimeout(done, 5));
  });
  expect(document.activeElement).toBe(play("Survival"));
});

test("a folder that cannot be used can be deleted, and is gone from the screen then", async () => {
  const problem = { code: "damagedFile" as const, message: "The file instance.json is damaged." };
  await open({ all: [], unusable: [{ id: "old-worlds", worlds: 1, problem }] }, none);

  fireEvent.click(screen.getByRole("button", { name: "Delete old-worlds" }));
  const dialog = within(screen.getByRole("dialog", { name: "Delete old-worlds?" }));
  dialog.getByRole("textbox", { name: /^There is 1 world in it\./ });
  await act(async () => {
    fireEvent.click(dialog.getByRole("button", { name: "Delete" }));
    await new Promise((done) => setTimeout(done, 5));
  });

  expect(names()).toEqual([]);
  expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 }));
});

test("the question goes when the folder is deleted, also when the others cannot be read then", async () => {
  const problem = { code: "damagedFile" as const, message: "The file instance.json is damaged." };
  await open({ all: [survival], unusable: [{ id: "old-worlds", worlds: 0, problem }] }, new Error("MC Launcher cannot read the folder."), {
    all: [survival],
    unusable: [],
  });

  fireEvent.click(screen.getByRole("button", { name: "Delete old-worlds" }));
  await act(async () => {
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
    await new Promise((done) => setTimeout(done, 5));
  });

  expect(screen.queryByRole("dialog")).toBeNull();
  screen.getByText("MC Launcher cannot read the folder.");

  // The card goes later, and the player is elsewhere by then.
  newInstance().focus();
  fireEvent.focus(window);
  await waitFor(() => expect(screen.queryByText("old-worlds")).toBeNull());
  expect(document.activeElement).toBe(newInstance());
});

test("when the folders cannot be read the screen says why and keeps what it had", async () => {
  await open({ all: [survival], unusable: [] }, new Error("MC Launcher cannot read the folder."), none);

  await comeBack();
  expect(screen.getAllByRole("alert")[0]!.textContent).toBe("MC Launcher cannot read the folder.");
  expect(names()).toEqual(["Survival"]);

  await comeBack();
  expect(screen.getByRole("alert").textContent).toBe("");
});

test("after the first sign-in the latest release is there alone, with Play as the only filled button", async () => {
  const latest = instance("minecraft-26-4-1", "Minecraft 26.4.1", "26.4.1", { installed: false });
  await open({ all: [latest], unusable: [], first: latest.id });

  screen.getByText("Welcome, PixelMarten. The latest Minecraft is set up for you.");
  screen.getByText(/downloaded the first time you press Play/);
  const mods = screen.getByRole("link", { name: /^Play with mods/ });
  expect(mods.getAttribute("href")).toBe("#/new-instance/modded");
  expect(screen.queryByRole("searchbox")).toBeNull();
  expect(names()).toEqual(["Minecraft 26.4.1", "When you want more"]);
  expect(screen.getByRole("link", { name: "Minecraft 26.4.1" }).getAttribute("href")).toBe("#/instance/minecraft-26-4-1");
  const filled = [...document.querySelectorAll(".button-primary")].map((button) => button.textContent);
  expect(filled).toEqual(["Play"]);
  await press(play("Minecraft 26.4.1"));
  expect(played).toEqual(["minecraft-26-4-1"]);
  cleanup();

  // It is one like the others once it was played, or once there is another.
  for (const all of [[{ ...latest, lastPlayed: 1_798_200_000 }], [latest, survival]]) {
    await open({ all, unusable: [], first: latest.id });
    screen.getByRole("searchbox");
    expect(screen.queryByRole("link", { name: /^Play with mods/ })).toBeNull();
    expect(names()).toHaveLength(all.length);
    cleanup();
  }
});

test("the button of the first start shows the download and the game, and keeps the keyboard", async () => {
  const latest = instance("minecraft-26-4-1", "Minecraft 26.4.1", "26.4.1", { installed: false });
  const once = { ...latest, installed: true, lastPlayed: 1_798_200_000 };
  await open({ all: [latest], unusable: [], first: latest.id }, { all: [once], unusable: [], first: latest.id });
  const button = play("Minecraft 26.4.1");
  button.focus();

  const starting = { ...task, instance: { id: latest.id, work: "launch" }, percent: 36, doneBytes: 36, totalBytes: 100 };
  await act(() => emit("core-event", { type: "task", data: starting }));
  expect(button.textContent).toBe("Downloading 36%");
  const game = { instance: latest.id, name: latest.name, colour: "violet", since: Date.now() / 1000, stopping: false };
  await act(() => emit("core-event", { type: "games", data: [game] }));
  await comeBack();

  // The core knows now that it was played, and the card stays as long as the screen is open.
  await waitFor(() => expect(screen.queryByText(/downloaded the first time you press Play/)).toBeNull());
  expect(button.getAttribute("aria-label")).toBe("Logs: Minecraft 26.4.1");
  expect(document.activeElement).toBe(button);
  expect(screen.queryByRole("searchbox")).toBeNull();

  // The Stop comes before it, so that it stays where it is, at the right edge.
  const stop = screen.getByRole("button", { name: "Stop game: Minecraft 26.4.1" });
  expect([...document.querySelectorAll(".instance-actions button")]).toEqual([stop, button]);
  await press(stop);
  screen.getByRole("heading", { name: "Stop the game of Minecraft 26.4.1?" });
});

test("the instance of the first start appears on the open screen as soon as it is made", async () => {
  const latest = instance("minecraft-26-4-1", "Minecraft 26.4.1", "26.4.1", { installed: false });
  await open(none, { all: [latest], unusable: [], first: latest.id });
  expect(names()).toEqual([]);

  await act(() => emit("core-event", { type: "firstInstance" }));
  await screen.findByRole("heading", { name: "Minecraft 26.4.1" });
});

test("whoever has signed out before the first game sees the usual screen", async () => {
  player = signedOut;
  const latest = instance("minecraft-26-4-1", "Minecraft 26.4.1", "26.4.1", { installed: false });
  await open({ all: [latest], unusable: [], first: latest.id });

  screen.getByRole("searchbox");
  expect(play("Minecraft 26.4.1").getAttribute("aria-disabled")).toBe("true");
});

test("a player without a sign-in is led to it, also before there is an instance", async () => {
  player = signedOut;
  await open(none);

  expect(screen.getByRole("link", { name: "Sign in" }).className).toContain("button-primary");
  expect(newInstance().className).not.toContain("button-primary");
});

test("while nobody knows the instances, the screen counts none", async () => {
  const isUncounted = () => {
    expect(document.body.textContent).not.toMatch(/\d/);
    expect(screen.queryByRole("searchbox")).toBeNull();
    expect(screen.queryByRole("group")).toBeNull();
    newInstance();
  };
  let resolve: (found: Instances) => void = () => undefined;
  await open(new Promise<Instances>((done) => (resolve = done)));
  isUncounted();
  resolve({ all: [survival], unusable: [] });
  await screen.findByRole("button", { name: "All 1" });
  cleanup();

  await open(new Error("MC Launcher cannot read the folder."));
  expect(screen.getByRole("alert").textContent).toBe("MC Launcher cannot read the folder.");
  isUncounted();
});

inBoth("Play plays the instance beside it, and says there why it does not: %s", async (way) => {
  layout = way;
  await open({ all: [pvp, survival], unusable: [] });

  await press(play("Survival"));
  expect(played).toEqual(["survival"]);

  refusal = { code: "unavailable", message: "The game is ready." };
  await press(play("PvP 1.8.9"));
  expect(cards().map((card) => within(card).getByRole("alert").textContent)).toEqual(["The game is ready.", ""]);

  refusal = undefined;
  await press(play("PvP 1.8.9"));
  expect(within(cards()[0]!).getByRole("alert").textContent).toBe("");
  expect(played).toEqual(["survival", "pvp-1-8-9", "pvp-1-8-9"]);
});

test("the same instances as a list have one line each, and the choice stays", async () => {
  const problem = { code: "damagedFile" as const, message: "The file instance.json is damaged." };
  await open({
    all: [
      { ...performance, lastPlayed: Date.now() / 1000 },
      { ...survival, installed: false },
      instance("testing", "Testing", "", { game: { version: "26.4.1-rc-4", type: "snapshot" }, worlds: 2 }),
    ],
    unusable: [{ id: "old-worlds", worlds: 0, problem }],
  });
  const pressed = () => within(screen.getByRole("group", { name: "Layout" })).getByRole("button", { pressed: true });
  expect(pressed().getAttribute("aria-label")).toBe("Cards");
  const before = names();

  await press(screen.getByRole("button", { name: "List" }));

  expect(pressed().title).toBe("List");
  expect(layout).toBe("list");
  expect(names()).toEqual(before);
  expect(cards().map((row) => row.querySelector("p")!.textContent)).toEqual([
    "26.4.1 · Fabric · 14 mods · 3 worlds · Played today",
    "26.4.1 · Vanilla · Not installed yet · Play downloads it first",
    "26.4.1-rc-4 · Vanilla · Snapshot · 2 worlds · Ready to play",
    "The file instance.json is damaged.",
  ]);
  // How it stands is at the right too, for a row with the room for it.
  expect(cards().map((row) => row.querySelector(".entry-row-state")?.textContent)).toEqual([
    "Played today",
    "Play downloads it first",
    "Ready to play",
    undefined,
  ]);
  // One button for each, two for the damaged one, and the name leads into the instance.
  expect(cards().map((row) => within(row).getAllByRole("button").length)).toEqual([1, 1, 1, 2]);
  expect(screen.queryByRole("link", { name: /^Manage/ })).toBeNull();
  expect(screen.getByRole("link", { name: "Survival" }).getAttribute("href")).toBe("#/instance/survival");
  await press(play("Survival"));
  expect(played).toEqual(["survival"]);
  screen.getByRole("button", { name: "Delete old-worlds" });
  cleanup();

  await open({ all: [survival], unusable: [] });
  expect(pressed().title).toBe("List");
});

test("a layout that cannot be kept goes back, and the screen says why", async () => {
  isKept = false;
  await open({ all: [survival], unusable: [] });

  await press(screen.getByRole("button", { name: "List" }));

  await screen.findByText("The setting was not saved.");
  screen.getByRole("link", { name: "Manage Survival" });
});

test("only the instance played last has a filled Play, and nothing takes its place", async () => {
  const filled = () => [...document.querySelectorAll(".button-primary")].map((button) => button.getAttribute("aria-label"));
  for (const way of ["cards", "list"] as const) {
    layout = way;
    await open({ all: [{ ...performance, lastPlayed: 1_798_200_000 }, pvp, survival], unusable: [] });
    expect(filled()).toEqual(["Play Fabric Performance"]);

    await press(screen.getByRole("button", { name: "Vanilla 2" }));
    expect(filled()).toEqual([]);
    await press(screen.getByRole("button", { name: "All 3" }));

    const launch = { ...task, instance: { id: "performance", work: "launch" } };
    await act(() => emit("core-event", { type: "task", data: launch }));
    expect(filled()).toEqual([]);
    const game = { instance: "performance", name: "Fabric Performance", colour: "violet", since: Date.now() / 1000, stopping: false };
    await act(() => emit("core-event", { type: "games", data: [game] }));
    expect(filled()).toEqual([]);
    cleanup();
  }

  // Without a game yet it is the first one.
  await open({ all: [pvp, survival], unusable: [] });
  expect(filled()).toEqual(["Play PvP 1.8.9"]);
});

inBoth("an instance says that its last game ended with an error: %s", async (way) => {
  layout = way;
  await open({ all: [pvp, survival], unusable: [] });
  const error = { code: "gameFailed", message: "The game ended with an error.", detail: "", cause: null };
  const steps = [{ part: "game", text: "Running the game", state: { type: "failed", error } }];
  const launch = { instance: "survival", steps, command: null, exitCode: 7 };
  await act(() => emit("core-event", { type: "launch", data: launch }));

  const [first, second] = cards();
  /** A row has it twice, and a style shows one of the two. */
  const looks = (text: string) => new Set(within(second!).getAllByText(text).map((words) => words.className));
  expect(first!.textContent).toContain("Ready to play");
  expect(looks("The game ended with an error.")).toEqual(new Set(["instance-needs-you"]));
  expect(second!.textContent).toContain("The game ended with an error. The logs say why.");
  const [toLogs] = within(second!).getAllByRole("link", { name: "The logs say why. Open the logs of Survival" });
  expect(toLogs!.textContent).toBe("The logs say why.");
  expect(toLogs!.getAttribute("href")).toBe("#/instance/survival/logs");

  // The check that the message advises goes on.
  const check = { ...task, instance: { id: "survival", work: "verify" } };
  await act(() => emit("core-event", { type: "task", data: check }));
  expect(looks("Checking the game files")).toEqual(new Set([""]));

  // The next try takes the place of the last one.
  await act(() => emit("core-event", { type: "launch", data: { ...launch, steps: [] } }));
  expect(within(second!).queryByText(/^The game ended with an error/)).toBeNull();
});

inBoth("without a sign-in nobody can play, and the screen says why and where to sign in: %s", async (way) => {
  layout = way;
  for (const state of [
    signedOut,
    { type: "signedOut", problem: { code: "account", message: "No licence." }, failed: "licence" } as const,
    { type: "askingXbox" } as const,
  ]) {
    player = state;
    await open({ all: [survival], unusable: [] });

    expect(play("Survival").getAttribute("aria-disabled")).toBe("true");
    const filled = [...document.querySelectorAll(".button-primary:not([aria-disabled=true])")];
    expect(filled.map((button) => button.textContent)).toEqual(["Sign in"]);
    const why = document.getElementById(play("Survival").getAttribute("aria-describedby")!)!;
    expect(why.textContent).toBe("Sign in with your Microsoft account to play.");
    expect(screen.getByRole("link", { name: "Sign in" }).getAttribute("href")).toBe("#/sign-in");
    await press(play("Survival"));
    expect(played).toEqual([]);
    cleanup();
  }

  // Before the core has said who is signed in, nothing is claimed.
  player = undefined;
  await open({ all: [survival], unusable: [] });
  expect(screen.queryByText(/^Sign in/)).toBeNull();
  expect(play("Survival").getAttribute("aria-disabled")).toBe("true");
});

test("Manage and the name lead to the instance, whatever its folder is called", async () => {
  await open({ all: [instance("été - Copy/1", "Summer", "1.8.9")], unusable: [] });

  const address = "#/instance/%C3%A9t%C3%A9%20-%20Copy%2F1";
  expect(screen.getByRole("link", { name: "Manage Summer" }).getAttribute("href")).toBe(address);
  expect(screen.getByRole("link", { name: "Summer" }).getAttribute("href")).toBe(address);
});

test("the instances are filtered by what they are and by their names", async () => {
  searchesWorlds = false;
  worldNames = Promise.resolve([{ instance: "survival", names: ["My worlds"] }]);
  const problem = { code: "damagedFile" as const, message: "Damaged." };
  await open({ all: [performance, pvp, survival], unusable: [{ id: "old-worlds", worlds: 0, problem }] });
  const show = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
  const search = () => screen.getByRole<HTMLInputElement>("searchbox", { name: "Search instances" });
  const type = (value: string) => fireEvent.change(search(), { target: { value } });
  const filter = () => within(screen.getByRole("group", { name: "Show" }));
  const pressed = () => filter().getAllByRole("button", { pressed: true }).map((button) => button.textContent);

  expect(names()).toEqual(["Fabric Performance", "PvP 1.8.9", "Survival", "old-worlds"]);
  expect(pressed()).toEqual(["All 4"]);
  screen.getByText("Sorted by last played");
  show("Modded 1");
  expect(names()).toEqual(["Fabric Performance"]);
  expect(pressed()).toEqual(["Modded 1"]);
  show("Vanilla 2");
  expect(names()).toEqual(["PvP 1.8.9", "Survival"]);

  type(" pvp ");
  expect(names()).toEqual(["PvP 1.8.9"]);
  type("worlds");
  expect(names()).toEqual([]);
  screen.getByText("No instance fits what you are looking for.");
  show("Show all instances");
  expect(names()).toHaveLength(4);
  expect(search().value).toBe("");
  expect(document.activeElement).toBe(search());
  type("worlds");
  expect(names()).toEqual(["old-worlds"]);
  expect(asksForWorlds).toBe(0);
});

test("what comes from a modpack or has a preset is modded, and has a filter of its own", async () => {
  const { loader } = performance;
  const pack = instance("pack", "Pack", "26.4.1", { loader, modpack: true });
  const preset = instance("preset", "Preset", "26.4.1", { loader, presets: ["mine"] });
  const both = instance("both", "Both", "26.4.1", { loader, modpack: true, presets: ["mine"] });
  // Fabric was removed from it, so none of its mods loads.
  const former = instance("former", "Former", "26.4.1", { modpack: true, presets: ["mine"] });
  await open({ all: [performance, pack, preset, both, former, survival], unusable: [] });
  const buttons = within(screen.getByRole("group", { name: "Show" })).getAllByRole("button");
  expect(buttons.map((button) => button.textContent)).toEqual(["All 6", "Modded 4", "Modpack 2", "Preset 2", "Vanilla 2"]);
  const shown = buttons.map((button) => {
    fireEvent.click(button);
    return names();
  });
  expect(shown.slice(1)).toEqual([["Fabric Performance", "Pack", "Preset", "Both"], ["Pack", "Both"], ["Preset", "Both"], ["Former", "Survival"]]);
});

test("the search finds an instance by its worlds, and says by which", async () => {
  worldNames = Promise.resolve([
    { instance: "performance", names: ["New castle", "Old castle", "Old village", "Old zoo"] },
    { instance: "survival", names: ["Old village"] },
    { instance: "old", names: ["Old village"] },
  ]);
  const old = { ...pvp, id: "old", name: "Old times", worlds: 1 };
  for (const way of ["cards", "list"] as const) {
    layout = way;
    asksForWorlds = 0;
    await open({ all: [performance, { ...survival, worlds: 1 }, old, pvp], unusable: [] });
    const type = (value: string) =>
      act(async () => {
        fireEvent.change(screen.getByRole("searchbox", { name: "Search instances and worlds" }), { target: { value } });
        await new Promise((done) => setTimeout(done));
      });
    const says = () => cards().map((card) => /(\d+ mods · )?(World: .*?|\d+ world)(?=( · )?(Ready|$))/.exec(card.textContent)![0]);
    // It opens a file of each world, so nobody does it before there is something to look for.
    await type("  ");
    expect(asksForWorlds).toBe(0);

    await type("old ");
    expect(names()).toEqual(["Fabric Performance", "Survival", "Old times"]);
    // Where the name of the instance fits, nothing changes.
    expect(says()).toEqual(["14 mods · World: Old castle and 2 more", "World: Old village", "1 world"]);
    // The first world stands out, and a tooltip has what may not fit.
    const world = screen.getByText("Old castle");
    expect(world.className).toBe("instance-world");
    const tips = [way === "cards" ? world.title : screen.getByRole("link", { name: "Fabric Performance" }).title];
    expect(tips).toEqual([way === "cards" ? "Old castle" : "Fabric Performance\nOld castle\nOld village\nOld zoo"]);
    await type("VILLAGE");
    expect(says()).toEqual(["14 mods · World: Old village", "World: Old village", "World: Old village"]);
    fireEvent.click(screen.getByRole("button", { name: "Modded 1" }));
    expect(names()).toEqual(["Fabric Performance"]);
    await type("desert");
    screen.getByText("No instance or world fits what you are looking for.");
    cleanup();
  }
});

test("while the names of the worlds are read, the search does not say that nothing fits", async () => {
  let answer: (names: WorldNames[]) => void = () => undefined;
  worldNames = new Promise((done) => (answer = done));
  await open({ all: [survival], unusable: [] });

  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "village" } });
  expect(names()).toEqual([]);
  expect(screen.queryByText(/^No instance/)).toBeNull();

  answer([{ instance: "survival", names: ["Old village"] }]);
  await waitFor(() => expect(names()).toEqual(["Survival"]));
});

test("a card follows the download of its game", async () => {
  const without = { ...survival, installed: false };
  await open({ all: [without, { ...pvp, installed: false }], unusable: [] }, { all: [survival, pvp], unusable: [] });
  // The events are heard once the tasks were asked for.
  await act(() => new Promise((done) => setTimeout(done)));
  const state = () => cards().map((card) => card.querySelector(".instance-about")!.lastChild!.textContent);
  const send = (task: Task) => act(() => emit("core-event", { type: "task", data: task }));

  await send(task);
  expect(state()).toEqual(["Getting the game", "Play downloads it first"]);
  // The button shows it, leads to the tray and keeps the keyboard.
  const button = within(cards()[0]!).getByRole("button");
  expect(button.textContent).toBe("Downloading 5%");
  expect(button.getAttribute("aria-label")).toBe("Downloading 5%: Survival. Open tasks");
  button.focus();
  const opened = vi.fn();
  window.addEventListener(OPEN_TRAY, opened, { once: true });
  fireEvent.click(button);
  expect(opened).toHaveBeenCalledOnce();
  expect(played).toEqual([]);
  await send({ ...task, percent: null });
  expect(button.textContent).toBe("Downloading");
  await send({ ...task, state: { type: "cancelling" } });
  expect(button.textContent).toBe("Cancelling");
  expect(state()[0]).toBe("Getting the game");
  const error = { code: "network" as const, message: "No answer." };
  await send({ ...task, state: { type: "failed", error }, ended: 1, ending: 0 });
  expect(state()).toEqual(["The download did not finish. Play tries again.", "Play downloads it first"]);
  const launch = { id: task.instance!.id, work: "launch" as const };
  await send({ ...task, instance: launch, state: { type: "failed", error }, ended: 1, ending: 0 });
  expect(state()).toEqual(["The game did not start. The logs say why.", "Play downloads it first"]);
  expect(button.textContent).toBe("Play");
  expect(document.activeElement).toBe(button);
  // Mods that are added change nothing about that, and the button shows them.
  const mods = { ...task, id: 9, instance: { id: task.instance!.id, work: "mods" as const, project: "iris" } };
  await send({ ...mods, percent: 7 });
  expect(state()).toEqual(["The game did not start. The logs say why.", "Play downloads it first"]);
  expect(button.textContent).toBe("Adding mods 7%");
  await send({ ...task, id: 2 });
  expect(state()).toEqual(["Getting the game", "Play downloads it first"]);
  expect(button.textContent).toBe("Downloading 5%");
  await send({ ...mods, state: { type: "failed", error }, ended: 1, ending: 0 });
  expect(state()).toEqual(["Getting the game", "Play downloads it first"]);
  await send({ ...task, id: 2, state: { type: "finished" }, ended: 2, ending: 1 });
  await waitFor(() => expect(state()).toEqual(["Ready to play", "Ready to play"]));
  // Everything is there, and the start did not work.
  const needsYou = () => document.querySelectorAll(".instance-needs-you").length;
  expect(needsYou()).toBe(0);
  await send({ ...task, id: 2, instance: launch, state: { type: "failed", error }, ended: 2, ending: 1 });
  expect(state()).toEqual(["The game did not start. The logs say why.", "Ready to play"]);
  const toLogs = screen.getAllByRole("link", { name: /^The logs say why\. Open the logs of/ })[0]!;
  expect(toLogs.getAttribute("href")).toMatch(/^#\/instance\/.+\/logs$/);
  expect(needsYou()).toBe(1);
  const check = { id: task.instance!.id, work: "verify" as const };
  await send({ ...task, id: 3, instance: check, percent: 40 });
  expect(state()).toEqual(["Checking the game files", "Ready to play"]);
  await send({ ...task, id: 3, instance: check, state: { type: "finished" }, ended: 3, ending: 2 });
  await waitFor(() => expect(state()).toEqual(["Ready to play", "Ready to play"]));
});

inBoth("nothing says that an instance is ready while its button shows work: %s", async (way) => {
  layout = way;
  const creative = { ...pvp, id: "creative", name: "Creative", installed: false, lastPlayed: null };
  const all = [survival, { ...pvp, lastPlayed: Date.now() / 1000 }, creative];
  await open({ all, unusable: [] });
  const looks = (at: number) => cards()[at]!.textContent;
  const send = (at: number, work: Partial<Task>, kind: InstanceWork) =>
    act(() => emit("core-event", { type: "task", data: { ...task, id: 5 + at, instance: { id: all[at]!.id, work: kind }, ...work } }));
  expect(looks(0)).toContain("Ready to play");
  expect(looks(1)).toContain("Played today");

  for (const [work, kind, state, button] of [
    [{ percent: 5, totalBytes: 100 }, "launch", "Getting the game", "Downloading 5%"],
    [{ percent: 5 }, "install", "Getting the game", "Downloading 5%"],
    [{ percent: 100, totalBytes: 100 }, "launch", "Starting the game", "Starting"],
    [{ percent: 5 }, "verify", "Checking the game files", "Checking 5%"],
    [{ percent: 7, part: "backUpWorld" }, "launch", "Backing up its worlds before the game starts", "Backing up 7%"],
  ] as const) {
    for (const at of [0, 1, 2]) {
      await send(at, work, kind);
      // It is there when its worlds get a backup.
      if ("part" in work) expect(looks(at)).not.toContain("Not installed yet");
      expect(looks(at)).toContain(state);
      expect(looks(at)).toContain(button);
      expect(looks(at)).not.toMatch(/Ready to play|Played today|Play downloads/);
    }
  }
  // The day of the last game holds also while mods are added.
  for (const at of [0, 1, 2]) await send(at, { percent: 7 }, "mods");
  for (const at of [0, 2]) expect(looks(at)).toContain("Changing its mods");
  for (const kind of ["packs", "shaders"] as const) {
    for (const at of [0, 1, 2]) await send(at, { percent: 7 }, kind);
    for (const at of [0, 2]) expect(looks(at)).toContain("Changing its packs");
    for (const at of [0, 2]) expect(looks(at)).not.toMatch(/Ready to play|Play downloads/);
  }
  for (const kind of ["backUpWorld", "restoreWorld", "deleteWorld"] as const) {
    for (const at of [0, 1, 2]) await send(at, { percent: 7 }, kind);
    for (const at of [0, 2]) expect(looks(at)).toContain("Changing its worlds");
    for (const at of [0, 2]) expect(looks(at)).not.toMatch(/Ready to play|Play downloads|Starting/);
  }
  expect(looks(1)).toContain("Played today");
});

test("the card of a game that runs says since when, and leads to its logs in place of Play", async () => {
  await open({ all: [survival, pvp], unusable: [] });
  await act(() => new Promise((done) => setTimeout(done)));
  const since = Date.now() / 1000 - 12 * 60;
  const game = { instance: survival.id, name: survival.name, colour: survival.colour, since, stopping: false };
  const tell = (games: RunningGame[]) => act(() => emit("core-event", { type: "games", data: games }));
  const state = () => cards()[0]!.querySelector(".instance-about")!.lastChild!.textContent;
  const before = state();
  const button = within(cards()[0]!).getByRole("button");
  button.focus();

  await tell([game]);
  // Only its own card has a Stop.
  expect(screen.getAllByRole("button", { name: /^Stop game/ }).map((stop) => stop.title)).toEqual(["Stop game"]);

  expect(state()).toBe("Running for 12 min");
  expect(button.textContent).toBe("Logs");
  expect(document.activeElement).toBe(button);
  expect(cards()[1]!.textContent).not.toContain("Running");
  fireEvent.click(screen.getByRole("button", { name: "Logs: Survival" }));
  expect(window.location.hash).toBe("#/instance/survival/logs");
  expect(played).toEqual([]);
  await tell([{ ...game, stopping: true }]);
  expect(state()).toBe("Stopping");
  expect(screen.getByRole("button", { name: "Stop game: Survival" }).getAttribute("aria-disabled")).toBe("true");
  await tell([]);
  expect(screen.queryByRole("button", { name: /^Stop game/ })).toBeNull();
  expect(document.activeElement).toBe(button);
  expect(state()).toBe(before);
  expect(button.textContent).toBe("Play");
  window.history.replaceState(null, "", "/");
});

test("of two games that run, the one whose Stop was pressed is stopped", async () => {
  await open({ all: [survival, pvp], unusable: [] });
  await act(() => new Promise((done) => setTimeout(done)));
  const games = [survival, pvp].map(({ id, name, colour }) => ({ instance: id, name, colour, since: 0, stopping: false }));
  await act(() => emit("core-event", { type: "games", data: games }));

  await press(screen.getByRole("button", { name: `Stop game: ${pvp.name}` }));
  screen.getByRole("heading", { name: `Stop the game of ${pvp.name}?` });
  await press(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop game" }));

  expect(stopped).toEqual([pvp.id]);

  // In a row it comes before the logs, which are where Play was.
  await press(screen.getByRole("button", { name: "List" }));
  const inRow = within(cards()[1]!).getAllByRole("button");
  expect(inRow.map((button) => button.getAttribute("aria-label"))).toEqual([`Stop game: ${pvp.name}`, `Logs: ${pvp.name}`]);
});

inBoth("a game is stopped after a question: %s", async (way) => {
  layout = way;
  await open({ all: [survival, pvp], unusable: [] });
  await act(() => new Promise((done) => setTimeout(done)));
  const game = { instance: survival.id, name: survival.name, colour: survival.colour, since: 0, stopping: false };
  const tell = (games: RunningGame[]) => act(() => emit("core-event", { type: "games", data: games }));
  const stop = () => screen.getByRole("button", { name: "Stop game: Survival" });
  const answer = (name: string) => press(within(screen.getByRole("dialog")).getByRole("button", { name }));
  const title = document.createElement("h1");
  title.tabIndex = -1;
  document.body.append(title);
  heading.current = title;
  await tell([game]);

  await press(stop());
  screen.getByRole("heading", { name: "Stop the game of Survival?" });
  await answer("Keep playing");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(stopped).toEqual([]);

  await press(stop());
  await answer("Stop game");
  expect(stopped).toEqual(["survival"]);
  expect(screen.queryByRole("dialog")).toBeNull();
  await tell([{ ...game, stopping: true }]);
  await press(stop());
  expect(screen.queryByRole("dialog")).toBeNull();

  // The Stop goes away with the game, and the keyboard is not lost with it.
  stop().focus();
  await tell([]);
  expect(document.activeElement).toBe(title);

  // The game ends while the question is open. It does not come back with the next game.
  await tell([game]);
  await press(stop());
  await tell([]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(title);
  await tell([game]);
  expect(screen.queryByRole("dialog")).toBeNull();
  title.remove();
});
