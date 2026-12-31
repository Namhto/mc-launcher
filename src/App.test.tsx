import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "./App";
import type { CoreError, SettingChange, Task } from "./core/bindings";

const backup: Task = {
  id: 4,
  title: "Long-term survival: backup of Oakridge",
  state: { type: "finished" },
  stage: "1.4 GB, kept in the instance",
  percent: 100,
  doneBytes: null,
  totalBytes: null,
  ended: 1_798_207_920,
  ending: 2,
};

afterEach(() => window.history.replaceState(null, "", "/"));

/** What the core keeps of the sidebar, and what it does when it is asked. */
interface Sidebar {
  collapsed: boolean;
  waits?: Promise<void>;
  refusal?: CoreError;
}

/** Draws the window of a core that has these tasks. */
async function openWindow(tasks: Task[] = [], sidebar: Sidebar = { collapsed: false }) {
  let asked = false;
  mockIPC(
    (command, args) => {
      asked ||= command === "tasks";
      if (command === "settings") {
        const now = () => ({ settings: { whenGameStarts: "keepOpen", java: {}, layout: "cards", collapsedSidebar: sidebar.collapsed }, problem: null });
        return sidebar.waits ? sidebar.waits.then(now) : now();
      }
      if (command === "change_setting") {
        // Tauri fails with the plain answer, not with an `Error`.
        // eslint-disable-next-line @typescript-eslint/only-throw-error
        if (sidebar.refusal) throw sidebar.refusal;
        const { change } = args as { change: SettingChange };
        if (change.type === "collapsedSidebar") sidebar.collapsed = change.data;
        return null;
      }
      if (command === "data_folder") return "";
      if (command === "presets") return { all: ["a", "b"].map((id) => ({ id, name: id, description: "", builds: "release", java: { memoryMb: null, gc: null, options: "", count: 0, off: 0 }, entries: [] })), unusable: [] };
      if (command === "preset_games") return { games: [], mods: 0, entries: [], problem: null };
      if (command === "instances") return { all: [], unusable: [] };
      if (command === "game_versions") return { latest: "26.4.1", versions: [], updated: 0, problem: null };
      if (command === "sign_in_state") return { type: "signedOut", problem: null, failed: null };
      if (command === "running_games") return [];
      if (command === "game_log") return { lines: [], first: 0, next: 0 };
      return command === "tasks" ? tasks : null;
    },
    { shouldMockEvents: true },
  );
  render(<App />);
  await expect.poll(() => asked).toBe(true);
}

const sidebar = () => within(screen.getByRole("navigation", { name: "Main" }));
const links = () => sidebar().getAllByRole("link");
const current = () => links().filter((link) => link.getAttribute("aria-current") === "page");
const title = () => screen.getByRole("heading", { level: 1 });

/** Goes to an address the way a link does, and waits until the page has heard of it. */
const go = (address: string) =>
  act(async () => {
    const moved = new Promise((done) =>
      window.addEventListener("hashchange", done, { once: true }),
    );
    window.location.hash = address;
    await moved;
  });

test("the window opens on the instances, with the way to every screen beside it", async () => {
  await openWindow();

  sidebar().getByText("MC Launcher");
  expect(links().map((link) => link.textContent)).toEqual([
    "Instances",
    "Presets",
    "Modpacks",
    "Servers",
    "Screenshots",
    "Settings",
    "Account Not signed in",
  ]);
  expect(current()).toEqual([links()[0]]);
  const main = within(screen.getByRole("main", { name: "MC Launcher" }));
  main.getByRole("heading", { level: 1, name: "Instances" });
  // Nothing has the keyboard before the player does something, and there is no task to show.
  expect(document.activeElement).toBe(document.body);
  expect(sidebar().getAllByRole("button").map((button) => button.textContent)).toEqual(["Collapse sidebar"]);
});

const arrow = (name: string, expanded: boolean) => sidebar().getByRole("button", { name, expanded });
const isCollapsed = () => document.querySelector(".sidebar")!.classList.contains("sidebar-collapsed");

test("the arrow collapses the sidebar and expands it, and every item keeps its name", async () => {
  const kept: Sidebar = { collapsed: false };
  await openWindow([], kept);
  const names = () => links().map((link) => link.textContent);
  const before = names();
  const button = arrow("Collapse sidebar", true);
  button.focus();

  fireEvent.click(button);

  // It is seen at once, and the same button has the keyboard.
  expect(arrow("Expand sidebar", false)).toBe(document.activeElement);
  expect(isCollapsed()).toBe(true);
  expect(names()).toEqual(before);
  await expect.poll(() => kept.collapsed).toBe(true);

  // Another screen does not change it.
  await go("#/presets");
  expect(isCollapsed()).toBe(true);
  fireEvent.click(arrow("Expand sidebar", false));
  expect(isCollapsed()).toBe(false);
  await expect.poll(() => kept.collapsed).toBe(false);
});

test("a sidebar that was left collapsed is never open for a moment", async () => {
  let answer = () => {};
  const waits = new Promise<void>((done) => (answer = done));
  const drawn = openWindow([], { collapsed: true, waits });
  await act(async () => {});
  expect(screen.queryByRole("navigation")).toBeNull();

  answer();
  await drawn;
  expect(isCollapsed()).toBe(true);
});

test("a width that cannot be kept goes back, and the arrow says why", async () => {
  const kept: Sidebar = { collapsed: false, refusal: { code: "newerFile", message: "The settings are from a newer launcher." } };
  await openWindow([], kept);

  fireEvent.click(arrow("Collapse sidebar", true));

  expect((await screen.findByText("The settings are from a newer launcher.")).role).toBe("alert");
  expect(isCollapsed()).toBe(false);
  kept.refusal = undefined;
  fireEvent.click(screen.getByRole("button", { name: /^Collapse sidebar/ }));
  await expect.poll(() => screen.queryByText("The settings are from a newer launcher.")).toBeNull();
  expect(isCollapsed()).toBe(true);
});

test("each link opens its screen, whose title takes the keyboard", async () => {
  await openWindow();

  const titles = [];
  for (const at of [1, 2, 3, 4, 5, 0]) {
    const link = links()[at]!;
    await go(link.getAttribute("href")!);
    titles.push(title().textContent);
    expect(current()).toEqual([link]);
    expect(document.activeElement).toBe(title());
  }

  expect(titles).toEqual([
    "Presets",
    "Modpacks",
    "Servers",
    "Screenshots",
    "Settings",
    "Instances",
  ]);

  // While nobody is signed in, the account leads to the sign-in, and is the current item there.
  await go(links()[6]!.getAttribute("href")!);
  expect(title().textContent).toBe("Sign in to play");
  expect(document.activeElement).toBe(title());
  expect(current()).toEqual([links()[6]]);
});

test("a preset opens from the list with the keyboard on its title, and its tabs leave it where it is", async () => {
  await openWindow();
  await go("#/presets");
  const press = (link: HTMLElement) =>
    act(async () => {
      const moved = new Promise((done) => window.addEventListener("hashchange", done, { once: true }));
      fireEvent.click(link);
      await moved;
    });
  await press(await screen.findByRole("link", { name: "b" }));
  expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 }));
  expect(await screen.findByRole("heading", { level: 1, name: "b" })).toBe(document.activeElement);
  expect(current().map((link) => link.textContent)).toEqual(["Presets"]);

  // A tab is another part of the same screen.
  const settings = within(await screen.findByRole("navigation", { name: "Parts of this preset" })).getByRole("link", { name: "Settings" });
  settings.focus();
  await press(settings);
  expect(settings.getAttribute("aria-current")).toBe("page");
  expect(document.activeElement).toBe(settings);
});

test("a click opens the screen here, whatever key is held", async () => {
  await openWindow();

  const keys = [{}, { ctrlKey: true }, { shiftKey: true }, { altKey: true }];
  for (const [at, held] of keys.entries()) {
    const link = links()[at + 1]!;
    const moved = new Promise((done) =>
      window.addEventListener("hashchange", done, { once: true }),
    );
    // False: the web view is kept from what it would do with such a click.
    expect(fireEvent.click(link, held)).toBe(false);
    await act(() => moved);
    expect(current()).toEqual([link]);
  }
});

test("after the first sign-in the window goes to the instances by itself, unless there is a message to read", async () => {
  const state = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };
  const tell = (event: object) => act(() => emit("core-event", event));
  await openWindow();

  await go("#/sign-in");
  await tell({ type: "signIn", data: { ...state, problem: { code: "storage", message: "It ends with MC Launcher." } } });
  await tell({ type: "firstInstance" });
  expect(title().textContent).toBe("Welcome, PixelMarten");

  await tell({ type: "signIn", data: state });
  await vi.waitFor(() => expect(title().textContent).toBe("Instances"));

  // The next sign-in is not the first one.
  await go("#/sign-in");
  expect(title().textContent).toBe("Welcome, PixelMarten");
});

test("a message about the sign-in stays to be read, and the button leads back to the instance", async () => {
  await openWindow();
  await go("#/sign-in/a%20pack/logs");
  const problem = { code: "storage", message: "It ends with MC Launcher." };
  await act(() => emit("core-event", { type: "signIn", data: { type: "signedIn", player: { name: "PixelMarten", face: null }, problem } }));
  expect(title().textContent).toBe("Welcome, PixelMarten");
  fireEvent.click(screen.getByRole("button", { name: "Back to the instance" }));
  await vi.waitFor(() => expect(title().textContent).toBe("a pack"));
  expect(window.location.hash).toBe("#/instance/a%20pack/logs");
});

test("who signs in from an instance is back at it, in the same part", async () => {
  const state = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };
  const tell = (data: object) => act(() => emit("core-event", { type: "signIn", data }));
  await openWindow();
  await go("#/instance/a%20pack/logs");
  await go("#/sign-in/a%20pack/logs");
  expect(screen.getByRole("link", { name: "a pack" }).getAttribute("href")).toBe("#/instance/a%20pack/logs");
  const before = window.history.length;

  await tell(state);
  await vi.waitFor(() => expect(title().textContent).toBe("a pack"));
  expect(window.location.hash).toBe("#/instance/a%20pack/logs");
  // Back does not lead to the sign-in again.
  expect(window.history.length).toBe(before);
});

test("each instance has a screen of its own, also when one leads to the other", async () => {
  await openWindow();
  for (const id of ["survival", "pvp"]) {
    await go(`#/instance/${id}`);
    expect(title().textContent).toBe(id);
    expect(document.activeElement).toBe(title());
  }
});

test("a new instance begins on Instances, and leads back there", async () => {
  await openWindow();
  const press = async (name: string, from: HTMLElement) => {
    const moved = new Promise((done) => window.addEventListener("hashchange", done, { once: true }));
    fireEvent.click(within(from).getByRole("link", { name }));
    await act(() => moved);
  };

  await press("New instance", screen.getByRole("main"));
  expect(title().textContent).toBe("New instance");
  expect(document.activeElement).toBe(title());
  await screen.findByRole("group", { name: "Game version" });
  // It belongs to Instances.
  expect(current()).toEqual([links()[0]]);

  await press("Instances", screen.getByRole("main"));
  expect(title().textContent).toBe("Instances");
});

test("a screen begins at its top", async () => {
  await openWindow();
  document.documentElement.scrollTop = 300;

  await go("#/presets");

  expect(document.documentElement.scrollTop).toBe(0);
});

test("when the last task goes with the keyboard on it, the keyboard is on the open screen's link", async () => {
  await openWindow([backup]);
  await go("#/servers");
  const servers = current()[0]!;
  const gone = () => act(() => emit("core-event", { type: "tasksGone", data: [backup.id] }));
  const again = () => act(() => emit("core-event", { type: "task", data: backup }));

  // In the tray.
  fireEvent.click(await screen.findByRole("button", { name: "Tasks" }));
  screen.getByRole("button", { name: "Clear finished" }).focus();
  await gone();
  expect(document.activeElement).toBe(servers);

  // On the button that opens it.
  await again();
  screen.getByRole("button", { name: "Tasks" }).focus();
  await gone();
  expect(document.activeElement).toBe(servers);

  // A press on an empty place has taken it from there, and nothing has it.
  await again();
  const button = screen.getByRole("button", { name: "Tasks" });
  button.focus();
  fireEvent.pointerDown(document.body);
  button.blur();
  await gone();
  expect(document.activeElement).toBe(document.body);

  // A keyboard that is elsewhere is left alone.
  await again();
  links()[0]!.focus();
  await gone();
  expect(document.activeElement).toBe(links()[0]);
});

test("a launch that fails opens its logs, unless the player has gone elsewhere", async () => {
  await openWindow();
  const error = { code: "network", message: "No answer." };
  const tell = async (instance: string, state: object) => {
    const steps = [{ part: "files", text: "Checking the game files", state }];
    await act(() => emit("core-event", { type: "launch", data: { instance, steps, command: null } }));
    // The page hears of a new address a moment later.
    await act(() => new Promise((done) => setTimeout(done, 20)));
  };

  await tell("été 100%", { type: "going" });
  expect(window.location.hash).toBe("");
  await tell("été 100%", { type: "failed", error });
  expect(window.location.hash).toBe("#/instance/%C3%A9t%C3%A9%20100%25/logs");
  expect(document.activeElement).toBe(title());

  // Another instance is elsewhere too.
  for (const elsewhere of ["#/new-instance", "#/instance/pvp"]) {
    await go(elsewhere);
    await tell("survival", { type: "failed", error });
    expect(window.location.hash).toBe(elsewhere);
  }
  // Whoever types something is left alone, also there, and so is whoever is at a dropdown.
  const field = document.body.appendChild(document.createElement("input"));
  const dropdown = document.body.appendChild(document.createElement("button"));
  dropdown.setAttribute("role", "combobox");
  for (const each of [field, dropdown]) {
    each.focus();
    await tell("pvp", { type: "failed", error });
    expect(window.location.hash).toBe("#/instance/pvp");
    each.remove();
  }
  const question = document.body.appendChild(document.createElement("dialog"));
  question.setAttribute("open", "");
  await tell("pvp", { type: "failed", error });
  expect(window.location.hash).toBe("#/instance/pvp");
  question.remove();
  await tell("pvp", { type: "failed", error });
  expect(window.location.hash).toBe("#/instance/pvp/logs");
});

test("each game that runs is in the sidebar, and leads to its logs", async () => {
  await openWindow();
  const since = Date.now() / 1000;
  const games = [
    { instance: "pvp", name: "PvP", colour: "violet", since: since - 720, stopping: false },
    { instance: "survival", name: "Survival", colour: "green", since, stopping: false },
  ];

  await act(() => emit("core-event", { type: "games", data: games }));

  expect(sidebar().getByRole("link", { name: "Running · 12 min PvP" }).getAttribute("href")).toBe("#/instance/pvp/logs");
  expect(sidebar().getByRole("link", { name: "Running Survival" }).querySelector(".block-green")).not.toBeNull();
  await act(() => emit("core-event", { type: "games", data: [] }));
  expect(sidebar().queryByRole("link", { name: /Running/ })).toBeNull();
});

test("the notice stands once on every screen, after what the screen says", async () => {
  await openWindow();
  const words = "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.";

  for (const address of [...links().map((link) => link.getAttribute("href")!), "#/new-instance", "#/instance/gone", "#/sign-in"]) {
    if (address !== window.location.hash) await go(address);
    const notice = screen.getByText(words);
    expect(screen.getByRole("main").compareDocumentPosition(notice) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
});
