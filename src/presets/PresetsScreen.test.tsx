import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { CoreError, EntrySeen, Instance, PresetChange, PresetSeen, PresetsSeen } from "../core/bindings";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { iconsInTests } from "../parts/icons-in-tests";
import { NO_JAVA } from "./java-in-tests";
import { PresetsScreen } from "./PresetsScreen";
import { forgetModNames } from "./useModNames";

const NONE = /^No presets yet\./;
const wrong = (message: string): CoreError => ({ code: "storage", message });

const entry = (project: string, more: Partial<EntrySeen> = {}): EntrySeen => ({ project, kind: "mod", short: `short-${project}`, ...more });
const preset = (id: string, more: Partial<PresetSeen> = {}): PresetSeen => ({ id, name: `Name of ${id}`, description: "", builds: "release", java: NO_JAVA, entries: [], ...more });

/** What is in the folder, and why it cannot be read. */
let there: PresetsSeen;
let unreadable: CoreError | undefined;
/** Why the next change is refused. */
let refusal: CoreError | undefined;
let asked: unknown[];
/** Which builds the file of the preset asked for each time that somebody wanted to know for which versions it is ready. */
let lookedAt: unknown[];
/** Until when a change is on its way into its file. */
let saving: Promise<void> | undefined;
/** The instances, with the presets that were applied to each. */
let instances: Pick<Instance, "name" | "presets">[];
let names: (projects: string[]) => (string | null)[] | CoreError;

/** Does what the core does with one preset. */
function changed(one: PresetSeen, change: PresetChange): PresetSeen {
  if (change.type === "name") return { ...one, name: change.data };
  if (change.type === "description") return { ...one, description: change.data };
  if (change.type === "builds") return { ...one, builds: change.data };
  if (change.type === "memory") return { ...one, java: { ...one.java, memoryMb: change.data } };
  if (change.type === "collector") return { ...one, java: { ...one.java, gc: change.data } };
  if (change.type === "javaOptions") return { ...one, java: { ...one.java, options: change.data, count: change.data ? change.data.split(" ").length : 0 } };
  return { ...one, entries: one.entries.filter(({ project, kind }) => project !== change.data.project || kind !== change.data.kind) };
}

function fail(answer: CoreError): never {
  // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
  throw answer;
}

beforeEach(() => {
  forgetModNames();
  window.location.hash = "#/presets";
  there = { all: [], unusable: [] };
  unreadable = refusal = undefined;
  asked = [];
  lookedAt = [];
  saving = undefined;
  instances = [];
  names = (projects) => projects.map((project) => `Mod ${project}`);
  const icons = iconsInTests();
  mockIPC((command, args) => {
    const given = args as { preset: string; name: string; change: PresetChange; projects: string[] };
    if (command === "icons") return icons.answer(args);
    if (command === "instances") return { all: instances, unusable: [] };
    if (command === "presets") return unreadable ? fail(unreadable) : { ...there, all: there.all.toSorted((one, other) => one.name.localeCompare(other.name)) };
    // Without an instance there is no version of the game to be ready for.
    if (command === "preset_games") lookedAt.push(there.all.find(({ id }) => id === given.preset)?.builds);
    if (command === "preset_games") return { games: [], mods: 0, entries: [], problem: null };
    if (command === "mod_names") {
      const answer = names(given.projects);
      return "code" in answer ? fail(answer) : answer;
    }
    asked.push([command, args]);
    if (refusal) fail(refusal);
    if (command === "create_preset" || command === "duplicate_preset") {
      const made = { ...there.all.find(({ id }) => id === given.preset), ...preset(given.name.toLowerCase().replaceAll(" ", "-"), { name: given.name }) };
      there = { ...there, all: [...there.all, made] };
      return made;
    }
    if (command === "change_preset") {
      const change = () => {
        const one = changed(there.all.find(({ id }) => id === given.preset)!, given.change);
        there = { ...there, all: there.all.map((before) => (before.id === one.id ? one : before)) };
        return one;
      };
      return saving ? saving.then(change) : change();
    }
    if (command === "delete_preset") {
      there = { all: there.all.filter(({ id }) => id !== given.preset), unusable: there.unusable.filter(({ id }) => id !== given.preset) };
    }
    return null;
  }, { shouldMockEvents: true });
});

/** Does it, and waits for what comes of it. */
const settled = (action: () => unknown) =>
  act(async () => {
    action();
    await Promise.resolve();
  });
afterEach(() => vi.restoreAllMocks());

const heading = createRef<HTMLHeadingElement>();
const open = () => render(<PresetsScreen heading={heading} />);
const press = (name: string | RegExp, within_: Pick<typeof screen, "getByRole"> = screen) => settled(() => fireEvent.click(within_.getByRole("button", { name })));
const pick = async (of: string, name: string) => {
  await press(of);
  await settled(() => fireEvent.click(screen.getByRole("menuitem", { name })));
};
const shown = () => screen.getByRole("heading", { level: 2 }).textContent;
const list = () => within(screen.getByRole("group", { name: "Your presets" })).getAllByRole("button");
const rows = () => screen.getAllByRole("rowheader").map((row) => row.textContent);
const field = (name: string) => screen.getByRole<HTMLInputElement>("textbox", { name });
const comeBack = () => settled(() => window.dispatchEvent(new Event("focus")));

test("without a preset there is a sentence and one button, which makes the first", async () => {
  open();
  await screen.findByText(NONE);
  expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["New preset"]);

  await press("New preset");
  const dialog = within(screen.getByRole("dialog", { name: "New preset" }));
  expect(document.activeElement).toBe(dialog.getByRole("textbox", { name: "Name" }));
  fireEvent.change(dialog.getByRole("textbox"), { target: { value: "My mods" } });
  await press("Create", dialog);

  expect(asked).toEqual([["create_preset", { name: "My mods" }]]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(shown()).toBe("My mods");
  expect(window.location.hash).toBe("#/presets/my-mods");
  // The keyboard goes on from the new one, where there is nothing to do but to add mods.
  expect(document.activeElement).toBe(screen.getByRole("heading", { level: 2 }));
  expect(screen.getByRole("link", { name: "Add mods" }).getAttribute("href")).toBe("#/add-to-preset/my-mods");
});

test("a name that the core refuses stays in the question with the reason", async () => {
  open();
  await screen.findByText(NONE);
  await press("New preset");
  refusal = wrong("Give the preset a name.");
  await press("Create");

  within(screen.getByRole("dialog")).getByText("Give the preset a name.");
  expect(there.all).toEqual([]);
});

test("each preset says how much is in it, and a press shows it", async () => {
  there.all = [
    preset("a", { entries: [entry("1"), entry("2"), entry("2", { kind: "datapack" })] }),
    preset("b", { entries: [entry("3")], description: "For houses" }),
    preset("c", { entries: [entry("4", { kind: "datapack" }), entry("5", { kind: "datapack" })] }),
    preset("d"),
  ];
  open();
  await screen.findByRole("group", { name: "Your presets" });

  expect(list().map((one) => one.textContent)).toEqual([
    "Name of a 2 mods, 1 data pack",
    "Name of b 1 mod",
    "Name of c 2 data packs",
    "Name of d Nothing in it yet",
  ]);
  expect(list().map((one) => one.getAttribute("aria-pressed"))).toEqual(["true", "false", "false", "false"]);
  await waitFor(() => expect(rows()).toEqual(["Mod 1", "Mod 2", "Mod 2Data pack"]));

  const before = window.history.length;
  await press(/^Name of b/);
  await waitFor(() => expect(shown()).toBe("Name of b"));
  screen.getByText("For houses");
  // Back leads to the screen before, and not from one preset to the next.
  expect(window.history.length).toBe(before);
  expect(window.location.hash).toBe("#/presets/b");
});

test("a mod has its short name until Modrinth says the other, and when it does not", async () => {
  there.all = [preset("a", { entries: [entry("1"), entry("2")] })];
  names = () => wrong("No network");
  const { unmount } = open();
  await waitFor(() => expect(rows()).toEqual(["short-1", "short-2"]));
  unmount();

  names = ([, ...others]) => ["Lamps", ...others.map(() => null)];
  open();
  await waitFor(() => expect(rows()).toEqual(["Lamps", "short-2"]));
});

test("a mod goes at once, and the keyboard goes to the next one", async () => {
  there.all = [preset("a", { entries: [entry("1"), entry("2", { kind: "datapack" }), entry("2")] })];
  open();
  await screen.findByRole("rowheader", { name: "Mod 1" });

  await press("More for Mod 1");
  await settled(() => fireEvent.click(screen.getByRole("menuitem", { name: "Open its page on Modrinth" })));
  expect(asked).toEqual([["open_mod_page", { project: "1" }]]);
  asked = [];

  await pick("More for Mod 1", "Remove");
  expect(asked).toEqual([["change_preset", { preset: "a", change: { type: "remove", data: { project: "1", kind: "mod" } } }]]);
  screen.getByText("Removed: Mod 1");
  expect(rows()).toEqual(["Mod 2Data pack", "Mod 2"]);
  expect((document.activeElement as HTMLElement).dataset.row).toBe("datapack 2");

  // One that cannot be saved stays, and the reason is there.
  refusal = wrong("The disk is full.");
  await press("More for Mod 2");
  await settled(() => fireEvent.click(screen.getByRole("menuitem", { name: "Remove" })));
  screen.getByText("Name of a was not changed. The disk is full.");
  expect(rows()).toHaveLength(2);
  expect(screen.queryByText(/^Removed/)).toBeNull();
});

test("the last mod gone, the keyboard stays in the preset", async () => {
  there.all = [preset("a", { entries: [entry("1")] })];
  open();
  await screen.findByRole("rowheader", { name: "Mod 1" });
  await pick("More for Mod 1", "Remove");

  screen.getByText(/^No mods in this preset yet\./);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Name of a" }));
});

test("name, description and builds are saved when the player is done with them", async () => {
  there.all = [preset("a", { entries: [entry("1")] })];
  open();
  await screen.findByRole("group", { name: "Your presets" });
  const change = (data: unknown) => ["change_preset", { preset: "a", change: data }];

  fireEvent.change(field("Name"), { target: { value: " Building " } });
  expect(asked).toEqual([]);
  await settled(() => fireEvent.keyDown(field("Name"), { key: "Enter" }));
  expect(shown()).toBe("Building");
  fireEvent.change(field("Description"), { target: { value: "For houses" } });
  await settled(() => fireEvent.blur(field("Description")));
  screen.getByText("For houses");

  const builds = screen.getByRole("combobox", { name: /^Builds/ });
  expect(entriesOf(builds)).toEqual(["Releases only", "Betas too"]);
  expect(screen.queryByText("Changed")).toBeNull();
  await settled(() => choose(builds, "Betas too"));
  screen.getByText("Changed");
  expect(asked).toEqual([
    change({ type: "name", data: "Building" }),
    change({ type: "description", data: "For houses" }),
    change({ type: "builds", data: "beta" }),
  ]);
});

test("a preset can bring Java settings, and leaves each open at first", async () => {
  there.all = [preset("a")];
  open();
  await screen.findByRole("heading", { level: 2, name: "Name of a" });
  expect(screen.queryByText("Changed")).toBeNull();
  expect(screen.queryByRole("link", { name: "Apply to an instance" })).toBeNull();
  const box = (name: string) => screen.getByRole("combobox", { name });
  expect(entriesOf(box("Memory for the game"))).toEqual(["As usual", "4 GB", "6 GB", "8 GB", "12 GB", "16 GB"]);

  choose(box("Memory for the game"), "6 GB");
  choose(box("Garbage collector"), "ZGC Very short pauses, for more memory. For when the game stutters and has 8\u00a0GB or more.");
  const options = screen.getByRole<HTMLInputElement>("textbox", { name: "Extra Java options" });
  fireEvent.change(options, { target: { value: "-server -Xss4M" } });
  fireEvent.blur(options);

  await waitFor(() => expect(there.all[0]!.java).toEqual({ memoryMb: 6144, gc: "zgc", options: "-server -Xss4M", count: 2, off: 0 }));
  await screen.findByRole("link", { name: "Apply to an instance" });
  screen.getByText("Changed");
  screen.getByText("Java settings only");
  choose(box("Memory for the game"), "As usual");
  choose(box("Garbage collector"), "As usual");
  await waitFor(() => expect(there.all[0]!.java).toMatchObject({ memoryMb: null, gc: null }));
});

test("options that are pasted over several lines stay apart", async () => {
  there.all = [preset("a")];
  open();
  await screen.findByRole("heading", { level: 2, name: "Name of a" });
  const options = screen.getByRole<HTMLInputElement>("textbox", { name: "Extra Java options" });
  fireEvent.paste(options, { clipboardData: { getData: () => "-Xss4M ^\r\n-server" } });
  expect(options.value).toBe("-Xss4M -server");
  fireEvent.blur(options);
  await waitFor(() => expect(there.all[0]!.java.options).toBe("-Xss4M -server"));
});

test("who deletes a preset with Java settings is told that they hold no longer", async () => {
  there.all = [preset("a", { java: { ...NO_JAVA, memoryMb: 6144 } })];
  open();
  await screen.findByRole("group", { name: "Your presets" });
  await pick("More for Name of a", "Delete");
  screen.getByText("The preset goes to the recycle bin. Your instances keep their mods, but no longer follow its Java settings.");
});

test("a size that somebody wrote into the file is one of the choices", async () => {
  there.all = [preset("a", { java: { ...NO_JAVA, memoryMb: 7168 } })];
  open();
  await screen.findByRole("heading", { level: 2, name: "Name of a" });
  expect(entriesOf(screen.getByRole("combobox", { name: "Memory for the game" }))).toEqual(["As usual", "4 GB", "6 GB", "7 GB", "8 GB", "12 GB", "16 GB"]);
});

test("alphas can be chosen only where the file has them already", async () => {
  there.all = [preset("a", { builds: "alpha" })];
  open();
  await screen.findByRole("group", { name: "Your presets" });
  expect(entriesOf(screen.getByRole("combobox", { name: /^Builds/ }))).toEqual(["Releases only", "Betas too", "Betas and alphas too"]);
});

test("a copy gets a name of its own and is shown", async () => {
  there.all = [preset("a", { entries: [entry("1")] })];
  open();
  await screen.findByRole("group", { name: "Your presets" });
  await pick("More for Name of a", "Duplicate");

  const dialog = within(screen.getByRole("dialog", { name: "Duplicate Name of a" }));
  expect(dialog.getByRole<HTMLInputElement>("textbox").value).toBe("Name of a copy");
  await press("Duplicate", dialog);
  expect(asked).toEqual([["duplicate_preset", { preset: "a", name: "Name of a copy" }]]);
  expect(shown()).toBe("Name of a copy");
});

test("after a question a preset is gone, and the next one is shown", async () => {
  there.all = [preset("a"), preset("b"), preset("c")];
  window.location.hash = "#/presets/b";
  open();
  await screen.findByRole("group", { name: "Your presets" });
  expect(shown()).toBe("Name of b");

  const remove = async () => {
    const name = shown();
    await pick(`More for ${name}`, "Delete");
    const dialog = within(screen.getByRole("dialog", { name: `Delete ${name}?` }));
    dialog.getByText("The preset goes to the recycle bin. Your instances keep their mods.");
    await press("Delete", dialog);
  };
  await remove();
  expect(asked).toEqual([["delete_preset", { preset: "b" }]]);
  await waitFor(() => expect(shown()).toBe("Name of c"));
  expect(document.activeElement).toBe(list()[1]);

  await remove();
  await waitFor(() => expect(shown()).toBe("Name of a"));
  await remove();
  await screen.findByText(NONE);
});

test("a file that cannot be used says why, and can be opened or deleted", async () => {
  there = { all: [preset("a")], unusable: [{ id: "broken", problem: wrong("The file is damaged.") }] };
  open();
  await screen.findByRole("group", { name: "Your presets" });
  await press("broken Cannot be read");
  await waitFor(() => expect(shown()).toBe("broken"));
  screen.getByText("The file is damaged.");
  await press("Open folder");
  await press("Delete");
  await press("Delete", within(screen.getByRole("dialog", { name: "Delete broken?" })));

  expect(asked).toEqual([
    ["show_presets_folder", {}],
    ["delete_preset", { preset: "broken" }],
  ]);
  await waitFor(() => expect(shown()).toBe("Name of a"));
});

test("the folder is read again when the player comes back to the window", async () => {
  unreadable = wrong("The folder cannot be read.");
  open();
  await screen.findByText("The folder cannot be read.");
  // Nobody knows that there is none.
  expect(screen.queryByText(NONE)).toBeNull();

  unreadable = undefined;
  there.all = [preset("a")];
  await comeBack();
  expect(shown()).toBe("Name of a");
  expect(screen.queryByText("The folder cannot be read.")).toBeNull();
});

test("a preset with another name stays the one that is shown", async () => {
  const brought = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  // The list has room for one entry.
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const at = this.matches(".presets-choice") ? [...this.parentElement!.children].indexOf(this) : 0;
    return new DOMRect(0, 68 * at, 230, 68);
  });
  there.all = [preset("a"), preset("b")];
  open();
  await screen.findByRole("group", { name: "Your presets" });
  expect(shown()).toBe("Name of a");
  // The core sorts them by their names.
  fireEvent.change(field("Name"), { target: { value: "Zeta" } });
  await settled(() => fireEvent.keyDown(field("Name"), { key: "Enter" }));
  await waitFor(() => expect(list().map((one) => one.textContent)).toEqual(["Name of b Nothing in it yet", "Zeta Nothing in it yet"]));
  expect(shown()).toBe("Zeta");
  // The list scrolls to its new place, and the window stays where the player types.
  expect(list()[0]!.parentElement!.scrollTop).toBe(68);
  expect(brought).not.toHaveBeenCalled();

  // The same when a file comes that sorts before it.
  there.all = [...there.all, preset("c", { name: "Aardvark" })];
  await comeBack();
  await waitFor(() => expect(list()).toHaveLength(3));
  expect(shown()).toBe("Zeta");
});

test("a text that is refused after the player went to another preset says so", async () => {
  there.all = [preset("a"), preset("b")];
  open();
  await screen.findByRole("group", { name: "Your presets" });
  refusal = wrong("This description is too long.");
  fireEvent.change(field("Description"), { target: { value: "a".repeat(301) } });
  // The browser takes the keyboard from the field before the press.
  fireEvent.blur(field("Description"));
  await press(/^Name of b/);

  await screen.findByText("Name of a was not changed. This description is too long.");
  await waitFor(() => expect(shown()).toBe("Name of b"));
});

test("what was said about one preset is not said about the next", async () => {
  there.all = [preset("a", { entries: [entry("1")] }), preset("b", { entries: [entry("1")] })];
  open();
  await screen.findByRole("rowheader", { name: "Mod 1" });
  await pick("More for Mod 1", "Remove");
  screen.getByText("Removed: Mod 1");
  await press(/^Name of b/);
  await waitFor(() => expect(shown()).toBe("Name of b"));
  expect(screen.queryByText("Removed: Mod 1")).toBeNull();
});

test("each mod has its own name, also when some of the names are known already", async () => {
  there.all = [preset("a", { entries: [entry("1")] })];
  const { unmount } = open();
  await screen.findByRole("rowheader", { name: "Mod 1" });
  unmount();

  there.all = [preset("a", { entries: [entry("1"), entry("2"), entry("3")] })];
  open();
  await waitFor(() => expect(rows()).toEqual(["Mod 1", "Mod 2", "Mod 3"]));
});

test("without any name there is no ID in its place", async () => {
  there.all = [preset("a", { entries: [entry("AANobbMI", { short: null }), entry("OCf6QSF2", { short: null, kind: "datapack" })] })];
  names = (projects) => projects.map(() => null);
  open();
  await waitFor(() => expect(rows()).toEqual(["Unknown mod", "Unknown data packData pack"]));
});

test("a preset can be applied once it has mods, and says which instances it was applied to", async () => {
  there.all = [preset("empty"), preset("full", { entries: [entry("a")] })];
  instances = [
    { name: "Survival", presets: ["full"] },
    { name: "Other", presets: ["gone"] },
    { name: "Building", presets: ["gone", "full"] },
  ];
  open();
  await screen.findByRole("heading", { level: 2, name: "Name of empty" });
  expect(screen.queryByRole("link", { name: "Apply to an instance" })).toBeNull();
  expect(screen.queryByText("Used by")).toBeNull();
  screen.getByText("Name, description, builds and Java settings");

  await press(/^Name of full/);
  expect(screen.getByRole("link", { name: "Apply to an instance" }).getAttribute("href")).toBe("#/apply-preset/full");
  screen.getByText("Survival, Building");
  screen.getByText("Name, description, builds, Java settings, and where the preset is used");
});

test("for which versions a preset is ready is asked once a change is in its file", async () => {
  there.all = [preset("a", { entries: [entry("1")] })];
  open();
  await screen.findByRole("heading", { level: 2 });
  await settled(() => undefined);
  let save = () => undefined as void;
  saving = new Promise((resolve) => (save = resolve));
  lookedAt = [];
  choose(screen.getByRole("combobox", { name: "Builds" }), "Betas too");
  await settled(() => undefined);
  expect(lookedAt).toEqual([]);
  await settled(save);
  await waitFor(() => expect(lookedAt).toEqual(["beta", "beta"]));
});
