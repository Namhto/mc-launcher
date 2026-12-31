import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { useShownId } from "../shell/route";
import { coreInTests, entry, preset, user, wrong } from "./core-in-tests";
import { NO_JAVA } from "./java-in-tests";
import { PresetScreen } from "./PresetScreen";

let core: ReturnType<typeof coreInTests>;

beforeEach(() => {
  window.location.hash = "";
  core = coreInTests();
});

/** Does it, and waits for what comes of it. */
const settled = (action: () => unknown) =>
  act(async () => {
    action();
    await Promise.resolve();
  });
const heading = createRef<HTMLHeadingElement>();
/** As the window has it: another preset is another screen. */
function Shown() {
  const id = useShownId();
  return <PresetScreen key={id} id={id} heading={heading} />;
}
const goTo = (address: string) =>
  act(async () => {
    const moved = new Promise((done) => window.addEventListener("hashchange", done, { once: true }));
    window.location.hash = address;
    await moved;
  });
const open = async (address = "#/preset/a") => {
  await goTo(address);
  const drawn = render(<Shown />);
  await screen.findByRole("navigation", { name: "Parts of this preset" });
  return drawn;
};
const openSettings = () => open("#/preset/a/settings");
const press = (name: string | RegExp, within_: Pick<typeof screen, "getByRole"> = screen) => settled(() => fireEvent.click(within_.getByRole("button", { name })));
const pick = async (of: string, name: string) => {
  await press(of);
  await settled(() => fireEvent.click(screen.getByRole("menuitem", { name })));
};
const title = () => screen.getByRole("heading", { level: 1 }).textContent;
const tabs = () => within(screen.getByRole("navigation")).getAllByRole("link");
const rows = () => screen.getAllByRole("rowheader").map((row) => row.textContent);
const field = (name: string) => screen.getByRole<HTMLInputElement>("textbox", { name });
const apply = () => screen.queryByRole("link", { name: "Apply to an instance" });
const newInstance = () => screen.queryByRole("link", { name: "New instance" });

test("a preset has a screen like the one of an instance", async () => {
  core.there.all = [preset("a", { entries: [entry("1"), entry("2")] }), preset("b")];
  await open();

  expect(title()).toBe("Name of a");
  expect(screen.getByRole("link", { name: "Presets" }).getAttribute("href")).toBe("#/presets");
  expect(apply()!.getAttribute("href")).toBe("#/apply-preset/a");
  expect(apply()!.className).toContain("button-primary");
  expect(newInstance()!.getAttribute("href")).toBe("#/new-with-preset/a");
  expect(newInstance()!.className).not.toContain("button-primary");
  expect(tabs().map((tab) => [tab.textContent, tab.getAttribute("href"), tab.getAttribute("aria-current")])).toEqual([
    ["Mods 2", "#/preset/a/mods", "page"],
    ["Resource packs", "#/preset/a/resource-packs", null],
    ["Shader packs", "#/preset/a/shader-packs", null],
    ["Settings", "#/preset/a/settings", null],
  ]);
  await waitFor(() => expect(rows()).toEqual(["Mod 1", "Mod 2"]));
  expect(screen.getByRole("link", { name: "Add mods" }).getAttribute("href")).toBe("#/add-to-preset/a/mods");

  await goTo("#/preset/a/settings");
  expect(tabs().map((tab) => tab.getAttribute("aria-current"))).toEqual([null, null, null, "page"]);
  expect(screen.queryByRole("table")).toBeNull();
  screen.getByRole("region", { name: "Memory for the game" });
});

/** What stands below the title about the instances. */
const usedBy = () => document.querySelector<HTMLElement>(".used-by")!;

test("the instances that use a preset stand below its title, and each leads to its screen", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] }), preset("b")];
  core.instances = [user("Survival", "a"), user("Other"), user("Building", "b", "a")];
  await open();
  await within(usedBy()).findByText("Used by");
  const links = within(usedBy()).getAllByRole("link");
  expect(links.map((link) => [link.textContent, link.title, link.getAttribute("href")])).toEqual([
    ["Survival", "Survival", "#/instance/survival"],
    ["Building", "Building", "#/instance/building"],
  ]);
  expect(links.every((link) => link.querySelector(".block-green"))).toBe(true);
  expect(within(usedBy()).queryByRole("button")).toBeNull();

  await goTo("#/preset/b/settings");
  await waitFor(() => expect(within(usedBy()).getAllByRole("link").map((link) => link.textContent)).toEqual(["Building"]));
});

test("a preset that no instance uses says so, and nothing is said while that is not known or the preset is gone", async () => {
  core.there.all = [preset("a")];
  core.instancesAreUnreadable = true;
  await open();
  // Its place is there all the same.
  expect(usedBy().textContent).toBe("\u00a0");
  expect(screen.getByText("The folder cannot be read.")).toBeTruthy();
  core.instancesAreUnreadable = false;
  await settled(() => window.dispatchEvent(new Event("focus")));
  await screen.findByText("No instance uses it");
  expect(screen.queryByText("The folder cannot be read.")).toBeNull();
  await goTo("#/preset/gone");
  await screen.findByText("This preset is not there any more.");
  expect(usedBy().textContent).toBe("\u00a0");
});

test("why the instances cannot be read is left to the table where there is one", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] })];
  core.instancesAreUnreadable = true;
  await open();
  await screen.findByRole("rowheader", { name: "Mod 1" });
  const said = () => screen.queryAllByText("The folder cannot be read.");
  await waitFor(() => expect(said()).toHaveLength(1));
  for (const tab of ["settings", "resource-packs", "mods"]) {
    await goTo(`#/preset/a/${tab}`);
    expect(said()).toHaveLength(1);
  }
  // One press asks for both, or the line of the instances would stay empty without a word.
  core.instancesAreUnreadable = false;
  core.instances = [user("Survival", "a")];
  await settled(() => fireEvent.click(screen.getByRole("button", { name: "Try again" })));
  await waitFor(() => expect(within(usedBy()).getByRole("link").textContent).toBe("Survival"));
  expect(said()).toHaveLength(0);
  // The table has its answer now, and does not say it when it happens later.
  core.instancesAreUnreadable = true;
  await settled(() => window.dispatchEvent(new Event("focus")));
  await waitFor(() => expect(said()).toHaveLength(1));
});

test("one whose file is damaged still names the instances that use it", async () => {
  core.there.unusable = [{ id: "broken", problem: wrong("The file is damaged.") }];
  core.instances = [user("Survival", "broken")];
  await goTo("#/preset/broken");
  render(<Shown />);
  await screen.findByText("The file is damaged.");
  await waitFor(() => expect(within(usedBy()).getByRole("link").textContent).toBe("Survival"));
});

test("four instances stand in the line, and of more the rest is in a menu that leads there too", async () => {
  core.there.all = [preset("a")];
  const names = ["One", "Two", "Three", "Four"];
  core.instances = names.map((name) => user(name, "a"));
  await open();
  const inLine = () => within(usedBy()).queryAllByRole("link").map((link) => link.textContent);
  await waitFor(() => expect(inLine()).toEqual(names));
  expect(within(usedBy()).queryByRole("button")).toBeNull();

  // Two of them have the same name.
  core.instances = [...core.instances, { ...user("Four", "a"), id: "four-2" }];
  await settled(() => window.dispatchEvent(new Event("focus")));
  await waitFor(() => expect(inLine()).toEqual(["One", "Two", "Three"]));
  const more = within(usedBy()).getByRole("button", { name: "2 more instances that use this preset" });
  expect(more.textContent).toBe("2 more");
  await settled(() => fireEvent.click(more));
  const entries = screen.getAllByRole("menuitem");
  expect(entries.map((one) => one.textContent)).toEqual(["Four", "Four"]);
  expect(entries.every((one) => one.querySelector(".block-green"))).toBe(true);
  await settled(() => fireEvent.click(entries[1]!));
  expect(window.location.hash).toBe("#/instance/four-2");
});

test("a new preset has one thing to do: to add mods", async () => {
  core.there.all = [preset("a")];
  await open();
  screen.getByText(/^No mods in this preset yet\./);
  expect(apply()).toBeNull();
  expect(newInstance()).toBeNull();
  expect(screen.getByRole("link", { name: "Add mods" }).className).toContain("button-primary");
  expect(tabs()[0]!.textContent).toBe("Mods");
});

test("one with Java settings alone opens on its settings, where Apply is the main action, and stays where it is when mods go", async () => {
  core.there.all = [preset("a", { java: { ...NO_JAVA, memoryMb: 6144 } }), preset("b", { java: { ...NO_JAVA, memoryMb: 6144 }, entries: [entry("1")] })];
  await open();
  expect(tabs().map((tab) => tab.getAttribute("aria-current"))).toEqual([null, null, null, "page"]);
  expect(apply()!.className).toContain("button-primary");
  await goTo("#/preset/a/mods");
  expect(apply()!.className).not.toContain("button-primary");

  await goTo("#/preset/b");
  await screen.findByRole("rowheader", { name: "Mod 1" });
  await pick("More for Mod 1", "Remove");
  screen.getByText(/^No mods in this preset yet\./);
});

test("one that is gone, or whose file cannot be used, says so and has nothing to press but the way back", async () => {
  core.there.unusable = [{ id: "broken", problem: wrong("The file is damaged.") }];
  await goTo("#/preset/gone");
  render(<Shown />);
  await screen.findByText("This preset is not there any more.");
  expect(screen.getAllByRole("link")).toHaveLength(1);
  expect(screen.queryByRole("button")).toBeNull();

  await goTo("#/preset/broken");
  await screen.findByText("The file is damaged.");
  expect(title()).toBe("broken");
});

test("a mod has its short name until Modrinth says the other, and when it does not", async () => {
  core.there.all = [preset("a", { entries: [entry("1"), entry("2")] })];
  core.names = () => wrong("No network");
  const { unmount } = await open();
  await waitFor(() => expect(rows()).toEqual(["short-1", "short-2"]));
  unmount();

  core.names = ([, ...others]) => ["Lamps", ...others.map(() => null)];
  render(<Shown />);
  await waitFor(() => expect(rows()).toEqual(["Lamps", "short-2"]));
});

test("a mod goes at once, and the keyboard goes to the next one", async () => {
  core.there.all = [preset("a", { entries: [entry("1"), entry("2", { kind: "datapack" }), entry("2")] })];
  await open();
  await screen.findByRole("rowheader", { name: "Mod 1" });

  await pick("More for Mod 1", "Open its page on Modrinth");
  expect(core.asked).toEqual([["open_mod_page", { project: "1" }]]);
  core.asked = [];

  await pick("More for Mod 1", "Remove");
  expect(core.asked).toEqual([["change_preset", { preset: "a", change: { type: "remove", data: { project: "1", kind: "mod" } } }]]);
  screen.getByText("Removed: Mod 1");
  expect(rows()).toEqual(["Mod 2Data pack", "Mod 2"]);
  expect((document.activeElement as HTMLElement).dataset.row).toBe("datapack 2");

  // One that cannot be saved stays, and the reason is there.
  core.refusal = wrong("The disk is full.");
  await pick("More for Mod 2", "Remove");
  screen.getByText("Name of a was not changed. The disk is full.");
  expect(rows()).toHaveLength(2);
  expect(screen.queryByText(/^Removed/)).toBeNull();
});

test("the last mod gone, the keyboard stays in the tab", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] })];
  await open();
  await screen.findByRole("rowheader", { name: "Mod 1" });
  await pick("More for Mod 1", "Remove");

  screen.getByText(/^No mods in this preset yet\./);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
});

test("name and builds are saved when the player is done with them", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] })];
  await openSettings();
  const change = (data: unknown) => ["change_preset", { preset: "a", change: data }];

  fireEvent.change(field("Name"), { target: { value: " Building " } });
  expect(core.asked).toEqual([]);
  await settled(() => fireEvent.keyDown(field("Name"), { key: "Enter" }));
  expect(title()).toBe("Building");
  expect(screen.queryByRole("textbox", { name: "Description" })).toBeNull();

  const builds = screen.getByRole("combobox", { name: /^Builds/ });
  expect(entriesOf(builds)).toEqual(["Releases only", "Betas too"]);
  await settled(() => choose(builds, "Betas too"));
  expect(core.asked).toEqual([
    change({ type: "name", data: "Building" }),
    change({ type: "builds", data: "beta" }),
  ]);
  // It stands on the screen, so nothing under More options has changed.
  expect(screen.queryByText("Changed")).toBeNull();
});

test("the memory is as usual until the slider sets it, and can be left as usual again", async () => {
  core.there.all = [preset("a")];
  await openSettings();
  const box = within(screen.getByRole("region", { name: "Memory for the game" }));
  const slider = await box.findByRole<HTMLInputElement>("slider");
  const move = (to: number) => {
    fireEvent.input(slider, { target: { value: String(to) } });
    fireEvent.change(slider);
  };
  const memory = () => core.there.all[0]!.java.memoryMb;
  box.getByText("As usual");
  box.getByText("The preset leaves this as usual, which is 4 GB here. Move the slider to set it.");
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  expect(box.queryByRole("button")).toBeNull();

  move(5632);
  await waitFor(() => expect(memory()).toBe(5632));
  box.getByText("Set by this preset");
  box.getByText("An instance follows this until it has its own memory. This computer has 16 GB. With mods, 4 to 8 GB is usual.");
  expect(slider.getAttribute("aria-valuetext")).toBe("5.5 GB");
  // Memory alone is something to apply.
  expect(apply()!.className).toContain("button-primary");
  // It stands above More options, so nothing in there has changed.
  expect(screen.queryByText("Changed")).toBeNull();

  move(13312);
  box.getByText(/^This leaves little for Windows/);
  fireEvent.click(box.getByRole("button", { name: "Leave it as usual" }));
  // The button is gone, and the keyboard is on the slider.
  expect(document.activeElement).toBe(slider);
  expect(slider.getAttribute("aria-valuetext")).toBe("4 GB");
  await waitFor(() => expect(memory()).toBeNull());
  expect(box.queryByRole("button")).toBeNull();
});

test("the garbage collector and Java options are under More options, and each is left open at first", async () => {
  core.there.all = [preset("a")];
  await openSettings();
  screen.getByText("Garbage collector and extra Java options");
  expect(screen.queryByText("Changed")).toBeNull();
  const collector = screen.getByRole("combobox", { name: "Garbage collector" });

  choose(collector, "ZGC Very short pauses, for more memory. For when the game stutters and has 8\u00a0GB or more.");
  const options = field("Extra Java options");
  fireEvent.change(options, { target: { value: "-server -Xss4M" } });
  fireEvent.blur(options);
  await waitFor(() => expect(core.there.all[0]!.java).toEqual({ memoryMb: null, gc: "zgc", options: "-server -Xss4M", count: 2, off: 0 }));
  screen.getByText("Changed");
  choose(collector, "As usual");
  await waitFor(() => expect(core.there.all[0]!.java.gc).toBeNull());
});

test("options that are pasted over several lines stay apart", async () => {
  core.there.all = [preset("a")];
  await openSettings();
  const options = field("Extra Java options");
  fireEvent.paste(options, { clipboardData: { getData: () => "-Xss4M ^\r\n-server" } });
  expect(options.value).toBe("-Xss4M -server");
  fireEvent.blur(options);
  await waitFor(() => expect(core.there.all[0]!.java.options).toBe("-Xss4M -server"));
});

test("alphas can be chosen only where the file has them already", async () => {
  core.there.all = [preset("a", { builds: "alpha" })];
  await openSettings();
  expect(entriesOf(screen.getByRole("combobox", { name: /^Builds/ }))).toEqual(["Releases only", "Betas too", "Betas and alphas too"]);
});

test("a preset gets another name from the menu beside its buttons", async () => {
  core.there.all = [preset("a")];
  await open();
  await pick("More", "Rename");
  const dialog = within(screen.getByRole("dialog", { name: "Rename Name of a" }));
  fireEvent.change(dialog.getByRole("textbox", { name: "Name" }), { target: { value: "" } });
  core.refusal = wrong("Give the preset a name.");
  await press("Rename", dialog);
  await dialog.findByText(/Give the preset a name\.$/);
  // It is said there alone.
  expect(screen.getAllByText(/Give the preset a name\.$/)).toHaveLength(1);

  core.refusal = undefined;
  fireEvent.change(dialog.getByRole("textbox", { name: "Name" }), { target: { value: "For houses" } });
  await press("Rename", dialog);
  await waitFor(() => expect(title()).toBe("For houses"));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a copy gets a name of its own and opens", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] })];
  await open();
  await pick("More", "Duplicate");

  const dialog = within(screen.getByRole("dialog", { name: "Duplicate Name of a" }));
  expect(dialog.getByRole<HTMLInputElement>("textbox").value).toBe("Name of a copy");
  await press("Duplicate", dialog);
  expect(core.asked).toEqual([["duplicate_preset", { preset: "a", name: "Name of a copy" }]]);
  await waitFor(() => expect(title()).toBe("Name of a copy"));
  expect(window.location.hash).toBe("#/preset/name-of-a-copy");
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("after a question a preset is gone, and the list is there in its place", async () => {
  core.there.all = [preset("a"), preset("b")];
  await open();
  const before = window.history.length;
  await pick("More", "Delete");
  const dialog = within(screen.getByRole("dialog", { name: "Delete Name of a?" }));
  dialog.getByText("The preset goes to the recycle bin. Your instances keep their mods and packs.");
  await press("Delete", dialog);
  expect(core.asked).toEqual([["delete_preset", { preset: "a" }]]);
  await waitFor(() => expect(window.location.hash).toBe("#/presets"));
  // The list takes its place in the history.
  expect(window.history.length).toBe(before);
});

test("who deletes a preset with Java settings is told that they hold no longer, and which instances follow them", async () => {
  core.there.all = [preset("a", { java: { ...NO_JAVA, memoryMb: 6144 } })];
  core.instances = [...["One", "Two", "Three", "Four", "Five"].map((name) => user(name, "a")), user("Other")];
  await open();
  await pick("More", "Delete");
  screen.getByText("The preset goes to the recycle bin. Your instances keep their mods and packs, but no longer follow its Java settings.");
  await screen.findByText("5 instances use it: One, Two, Three, Four, Five");
});

test("a text that is refused after the player went to another preset says so there", async () => {
  core.there.all = [preset("a"), preset("b")];
  await openSettings();
  core.refusal = wrong("This name is too long.");
  fireEvent.change(field("Name"), { target: { value: "a".repeat(61) } });
  // The way back through the history takes the field away without leaving it first.
  await goTo("#/preset/b");

  await screen.findByText("Name of a was not changed. This name is too long.");
  expect(title()).toBe("Name of b");
});

test("a reason that stood there for a moment is said again on the next screen, below the tabs where it moves none of them", async () => {
  core.there.all = [preset("a"), preset("b")];
  await openSettings();
  core.refusal = wrong("This name is too long.");
  fireEvent.change(field("Name"), { target: { value: "a".repeat(61) } });
  await settled(() => fireEvent.blur(field("Name")));
  const reason = await screen.findByText(/^Name of a was not changed/);
  expect(screen.getByRole("navigation").compareDocumentPosition(reason) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  await goTo("#/preset/b");
  await screen.findByText("Name of a was not changed. This name is too long.");
  expect(title()).toBe("Name of b");
});

test("without any name there is no ID in its place", async () => {
  core.there.all = [preset("a", { entries: [entry("AANobbMI", { short: null }), entry("OCf6QSF2", { short: null, kind: "datapack" })] })];
  core.names = (projects) => projects.map(() => null);
  await open();
  await waitFor(() => expect(rows()).toEqual(["Unknown mod", "Unknown data packData pack"]));
});

test("each mod has its own name, also when some of the names are known already", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] })];
  const { unmount } = await open();
  await screen.findByRole("rowheader", { name: "Mod 1" });
  unmount();

  core.there.all = [preset("a", { entries: [entry("1"), entry("2"), entry("3")] })];
  render(<Shown />);
  await waitFor(() => expect(rows()).toEqual(["Mod 1", "Mod 2", "Mod 3"]));
});

test("for which versions a preset is ready is asked once a change is in its file, and not for a look at its settings", async () => {
  core.there.all = [preset("a", { entries: [entry("1")] })];
  await open();
  await waitFor(() => expect(core.lookedAt).toEqual(["release", "release"]));
  core.lookedAt = [];
  await goTo("#/preset/a/settings");
  await goTo("#/preset/a/mods");
  await goTo("#/preset/a/settings");
  expect(core.lookedAt).toEqual([]);

  let save = () => undefined as void;
  core.saving = new Promise((resolve) => (save = resolve));
  choose(screen.getByRole("combobox", { name: "Builds" }), "Betas too");
  await settled(() => undefined);
  expect(core.lookedAt).toEqual([]);
  await settled(save);
  await waitFor(() => expect(core.lookedAt).toEqual(["beta", "beta"]));
});
