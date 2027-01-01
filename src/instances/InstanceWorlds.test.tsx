import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Begun, CoreError, Task, World, WorldBackup } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { clock } from "../tasks/format";
import { day } from "../text/day";
import { InstanceWorlds } from "./InstanceWorlds";

/** What the core has, and why it shows no folder, when it does not. */
let worlds: World[] | CoreError;
let refusal: CoreError | undefined;
let shown: string[];
let backups: WorldBackup[] | CoreError;
/** What the core was asked to do, and what comes of it. */
let did: unknown[];
let begun: Begun;
let icons: ReturnType<typeof iconsInTests>;

const PLAYED = 1_797_518_200;
const world = (name: string, more: Partial<World> = {}): World => ({ folder: name, shownFolder: more.folder ?? name, name, mode: "survival", lastPlayed: PLAYED, size: 1536 * 1024 * 1024, savedIn: null, fault: null, picture: null, ...more });
const backup = (file: string, more: Partial<WorldBackup> = {}): WorldBackup => ({ file, world: "Oakridge", name: "Oakridge", made: PLAYED, reason: "player", size: 212 * 1024 * 1024, ...more });
/** What goes on for a world, or how it ended. */
const task = (work: "backUpWorld" | "restoreWorld" | "deleteWorld", state: Task["state"] = { type: "running" }, more: Partial<Task> = {}): Task => ({
  id: 1,
  title: "",
  stage: "",
  state,
  percent: 40,
  instance: { id: "pvp", work, project: work === "restoreWorld" ? "a.zip" : "Oakridge" },
  ...more,
});
const error: CoreError = { code: "storage", message: "MC Launcher cannot read the folder." };

beforeEach(() => {
  worlds = [world("Oakridge")];
  refusal = undefined;
  shown = [];
  backups = [];
  did = [];
  begun = { type: "task", data: 1 };
  window.location.hash = "";
  icons = iconsInTests({ Oakridge: { picture: "data:image/png;base64,AA" } });
  mockIPC((command, args) => {
    if (command === "icons") return icons.answer(args);
    if (command === "worlds") {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
      if ("code" in worlds) throw worlds;
      return worlds;
    }
    if (command === "world_backups") {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
      if ("code" in backups) throw backups;
      return backups;
    }
    if (["back_up_world", "delete_world", "restore_world", "delete_world_backup", "show_backups_folder"].includes(command)) {
      did.push([command, args]);
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
      if (refusal) throw refusal;
      return ["back_up_world", "delete_world", "restore_world"].includes(command) ? begun : null;
    }
    if (command === "show_world_folder") {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
      if (refusal) throw refusal;
      const { instance, folder } = args as { instance: string; folder: string };
      shown.push(`${instance}/${folder}`);
      return null;
    }
    throw new Error(command);
  });
});

const settled = (does = () => {}) =>
  act(async () => {
    does();
    await Promise.resolve();
  });
interface Shown {
  count?: number;
  tasks?: Task[];
  since?: number;
  folder?: string;
}
const tab = ({ count = 1, tasks = [], since, folder }: Shown = {}) => <InstanceWorlds id="pvp" tasks={tasks} since={since} count={count} folder={folder} />;
const open = async (count = 1, more: Shown = {}) => {
  const view = render(tab({ count, ...more }));
  await settled();
  return { ...view, now: (next: Shown) => settled(() => view.rerender(tab({ count, ...more, ...next }))) };
};
/** What each row says, without the menu. */
const rows = () => within(screen.getByRole("table")).getAllByRole("row").slice(1).map((row) => [...row.children].slice(0, 4).map((cell) => cell.textContent));
const comeBack = () => settled(() => void window.dispatchEvent(new Event("focus")));

test("each world has its mode, the day it was played last and its size", async () => {
  worlds = [
    world("Oakridge"),
    world("Redstone lab", { mode: "creative", size: 212 * 1024 * 1024 }),
    world("Map", { mode: "adventure" }),
    world("Watch", { mode: "spectator" }),
    world("Run 7", { mode: "hardcore" }),
  ];
  await open();
  const at = day(PLAYED);
  expect(rows()).toEqual([
    ["Oakridge", "Survival", at, "1.5 GB"],
    ["Redstone lab", "Creative", at, "212 MB"],
    ["Map", "Adventure", at, "1.5 GB"],
    ["Watch", "Spectator", at, "1.5 GB"],
    ["Run 7", "Hardcore", at, "1.5 GB"],
  ]);
  screen.getByText("Worlds belong to this instance. No other instance uses them.");
});

test("another version is named with what it means here", async () => {
  worlds = [
    world("a", { savedIn: { version: "1.21.4", age: "older" } }),
    world("b", { savedIn: { version: "26.4.1", age: "newer" } }),
    world("c", { savedIn: { version: "20w14∞", age: null } }),
    world("d", { savedIn: { version: null, age: "older" } }),
    world("e", { savedIn: { version: null, age: "newer" } }),
  ];
  await open();
  const older = "Minecraft converts it for good when you open it. Play makes a backup first.";
  const newer = "This instance is older, so the world may not open or may lose blocks.";
  // Only what can do harm stands out.
  expect([...document.querySelectorAll(".packs-fault")].map((one) => one.closest("tr")!.getAttribute("aria-label"))).toEqual(["b", "e"]);
  expect(rows().map(([name]) => name)).toEqual([
    `aSaved in 1.21.4. ${older}`,
    `bSaved in 26.4.1. ${newer}`,
    "cSaved in 20w14∞.",
    `dSaved in an older version. ${older}`,
    `eSaved in a newer version. ${newer}`,
  ]);
});

test("a world that cannot be read is there with the reason", async () => {
  const unknown = { mode: null, lastPlayed: null, size: 2048 };
  worlds = [world("Broken", { ...unknown, fault: "damaged" }), world("Held", { ...unknown, fault: "closed" })];
  await open();
  expect(rows()).toEqual([
    ["BrokenThis world is damaged. Minecraft may offer to repair it.", "", "", "2.0 KB"],
    ["HeldThis world cannot be read. Another program may be using it.", "", "", "2.0 KB"],
  ]);
});

test("two worlds with one name are told apart by their folders", async () => {
  worlds = [world("New World"), world("New World", { folder: "New World (1)\u200b", shownFolder: "New World (1)" }), world("Other")];
  await open();
  expect(rows().map(([name]) => name)).toEqual(["New WorldFolder: New World", "New WorldFolder: New World (1)", "Other"]);
});

test("a world has the picture that the game took, and another one when that is new", async () => {
  worlds = [world("Oakridge", { picture: "1" }), world("Plain")];
  await open();
  await waitFor(() => expect(document.querySelectorAll("img")).toHaveLength(1));
  const of = { type: "world", data: { instance: "pvp", folder: "Oakridge" } };
  expect(icons.asked).toEqual([of]);
  await comeBack();
  expect(icons.asked).toHaveLength(1);
  worlds = [world("Oakridge", { picture: "2" })];
  await comeBack();
  expect(icons.asked).toEqual([of, of]);
});

const show = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name: `More for ${name}` }));
  await settled(() => void fireEvent.click(screen.getByRole("menuitem", { name: "Show in folder" })));
};

test("the menu of a world shows its folder, or why not", async () => {
  worlds = [world("New World"), world("New World", { folder: "New World (1)" })];
  await open();
  const second = "New World in the folder New World (1)";
  refusal = error;
  await show(second);
  const said = screen.getByText(error.message);
  // The same answer is news again.
  await show(second);
  expect(screen.getByText(error.message)).not.toBe(said);
  refusal = undefined;
  await show(second);
  expect(shown).toEqual(["pvp/New World (1)"]);
  expect(screen.queryByText(error.message)).toBeNull();
});

test("a world that is gone leaves the list, and the keyboard goes to the next one", async () => {
  worlds = [world("Oakridge"), world("Mine")];
  await open(2);
  worlds = [world("Oakridge")];
  refusal = { code: "invalidInput", message: "The folder with the worlds has no Mine any more." };
  await show("Mine");
  screen.getByText(refusal.message);
  expect(rows()).toHaveLength(1);
  expect(document.activeElement).toBe(screen.getByRole("row", { name: "Oakridge" }));
  // It is old news when the player comes back.
  await comeBack();
  expect(screen.queryByText(refusal.message)).toBeNull();
});

test("a world whose folder does not open keeps the keyboard", async () => {
  await open();
  // The list is a new one, as it comes over the bridge.
  worlds = [world("Oakridge")];
  refusal = error;
  await show("Oakridge");
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "More for Oakridge" }));
});

test("the tab says that it looks as long as nobody knows the worlds", async () => {
  render(tab({ count: 2 }));
  expect(screen.getAllByRole("status")[0]!.textContent).toBe("Looking at the worlds");
  await settled();
  expect(screen.getAllByRole("status").map((one) => one.textContent).join("")).toBe("");
});

test("an instance without worlds says how one gets here", async () => {
  worlds = [];
  await open(0);
  screen.getByText("No worlds yet. Press Play and create one in the game.");
  expect(screen.queryByRole("table")).toBeNull();
  // The player has made one in the game.
  worlds = [world("Mine")];
  await comeBack();
  expect(rows()).toHaveLength(1);
});

test("one look ends before the next begins, and the last one counts", async () => {
  await open();
  const answers: ((worlds: World[]) => void)[] = [];
  mockIPC((command) => {
    if (command === "world_backups") return [];
    if (command === "worlds") return new Promise<World[]>((resolve) => void answers.push(resolve));
    throw new Error(command);
  });
  await comeBack();
  await comeBack();
  await comeBack();
  expect(answers).toHaveLength(1);
  await settled(() => answers[0]!([world("Old")]));
  expect(answers).toHaveLength(2);
  await settled(() => answers[1]!([world("New")]));
  expect(rows().map(([name]) => name)).toEqual(["New"]);
  expect(answers).toHaveLength(2);
});

test("the worlds are looked at again when a game has ended", async () => {
  const view = await open();
  worlds = [world("Oakridge"), world("Mine")];
  await view.now({ since: 1 });
  expect(rows()).toHaveLength(2);
});

test("a folder that cannot be read is said, and can be looked at again", async () => {
  worlds = error;
  await open(2);
  screen.getByText("MC Launcher cannot read the folder.");
  expect(screen.queryByText(/No worlds yet/)).toBeNull();
  worlds = [world("Oakridge")];
  await settled(() => void fireEvent.click(screen.getByRole("button", { name: "Try again" })));
  // The button is gone, and the keyboard is not.
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Worlds" }));
  expect(rows()).toHaveLength(1);
  expect(screen.queryByText("MC Launcher cannot read the folder.")).toBeNull();
});

/** The names of the backups, in their order. */
const listed = () => screen.queryAllByRole("group").map((one) => one.getAttribute("aria-label"));
const press = (name: string) => settled(() => void fireEvent.click(screen.getByRole("button", { name })));
const choose = async (of: string, entry: string) => {
  await press(of);
  await settled(() => void fireEvent.click(screen.getByRole("menuitem", { name: entry })));
};
const WHEN = `${day(PLAYED)}, ${clock(PLAYED)}`;

test("a world is backed up from its row, which says how far it is", async () => {
  worlds = [world("Oakridge"), world("Mine")];
  const view = await open(2);
  await press("Back up Oakridge");
  expect(did).toEqual([["back_up_world", { instance: "pvp", folder: "Oakridge" }]]);
  await view.now({ tasks: [task("backUpWorld")] });
  expect(screen.getByRole("button", { name: "Backing up 40%: Oakridge. Open tasks" }).textContent).toBe("Backing up 40%");
  screen.getByRole("button", { name: "Back up Mine" });
  await view.now({ tasks: [task("backUpWorld", { type: "finished" }, { stage: "The backup is ready", ending: 1 })] });
  expect(screen.getAllByRole("status").map((one) => one.textContent)).toContain("The backup is ready");
  screen.getByRole("button", { name: "Back up Oakridge" });
  // It is old news when the player comes back.
  await view.now({ tasks: [] });
  expect(screen.queryByText("The backup is ready")).toBeNull();
});

test("why there is no backup is said on the tab", async () => {
  const view = await open();
  begun = { type: "inTheWay", data: "game" };
  await press("Back up Oakridge");
  screen.getByText("The game of this instance is running. Stop it first, then try again.");
  begun = { type: "task", data: 1 };
  await press("Back up Oakridge");
  expect(screen.queryByText(/is running/)).toBeNull();
  await view.now({ tasks: [task("backUpWorld", { type: "failed", error }, { ending: 1 })] });
  screen.getByText(error.message);
  refusal = { code: "invalidInput", message: "It is gone." };
  await press("Back up Oakridge");
  screen.getByText("It is gone.");
});

test("a world is deleted after a question, and the keyboard goes to the next one", async () => {
  worlds = [world("Oakridge"), world("Mine"), world("Other")];
  const view = await open(3);
  await choose("More for Oakridge", "Delete");
  screen.getByText(/^It gets a backup first\./);
  await press("Cancel");
  expect(did).toEqual([]);
  await choose("More for Oakridge", "Delete");
  begun = { type: "inTheWay", data: "copy" };
  await press("Delete");
  screen.getByText("Something else is going on for this instance. Try again when it is done.");
  begun = { type: "task", data: 1 };
  await press("Delete");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(did.at(-1)).toEqual(["delete_world", { instance: "pvp", folder: "Oakridge" }]);
  await view.now({ tasks: [task("deleteWorld")] });
  screen.getByRole("button", { name: "Deleting 40%: Oakridge. Open tasks" }).focus();
  worlds = [world("Mine"), world("Other")];
  backups = [backup("a.zip", { world: null, reason: "beforeDelete" })];
  await view.now({ tasks: [task("deleteWorld", { type: "finished" }, { ending: 1 })] });
  expect(document.activeElement).toBe(screen.getByRole("row", { name: "Mine" }));
  expect(listed()).toEqual([`Oakridge, ${WHEN}`]);
});

test("the tab has the backups of deleted worlds alone, each with Restore", async () => {
  backups = [
    backup("a.zip", { world: null, name: "Old island", reason: "beforeDelete" }),
    backup("b.zip"),
    backup("c.zip", { world: null, name: "Old island", made: PLAYED - 86400, size: 1024 }),
  ];
  const view = await open();
  const part = within(screen.getByRole("region", { name: "Backups of deleted worlds" }));
  part.getByText(`Before you deleted the world, ${WHEN} · 212 MB`);
  expect(listed()).toEqual([`Old island, ${WHEN}`, `Old island, ${day(PLAYED - 86400)}, ${clock(PLAYED)}`]);
  // Nothing is in its way, so nothing is asked.
  await press(`Restore: Old island, ${WHEN}`);
  expect(did).toEqual([["restore_world", { instance: "pvp", file: "a.zip", to: "new" }]]);
  await view.now({ tasks: [task("restoreWorld")] });
  expect(screen.getAllByText("Restoring 40%")).toHaveLength(1);
  backups = [];
  await view.now({ tasks: [task("restoreWorld", { type: "finished" }, { stage: "The world is back", ending: 1 })] });
  screen.getByText("The world is back");
  expect(screen.queryByText("Backups of deleted worlds")).toBeNull();
});

test("a world that comes back is brought into view, and has the keyboard", async () => {
  const into = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  backups = [backup("a.zip", { world: null, name: "Old island" }), backup("b.zip", { world: null, name: "Mine" })];
  const view = await open();
  const restore = screen.getByRole("button", { name: `Restore: Old island, ${WHEN}` });
  restore.focus();
  await press(`Restore: Old island, ${WHEN}`);
  await view.now({ tasks: [task("restoreWorld")] });
  worlds = [world("Oakridge"), world("Old island")];
  backups = [backups[1] as WorldBackup];
  await view.now({ tasks: [task("restoreWorld", { type: "finished" }, { ending: 1 })] });
  expect(document.activeElement).toBe(screen.getByRole("link", { name: "Old island" }));
  expect(into.mock.contexts.at(-1)).toBe(screen.getByRole("row", { name: "Old island" }));
  into.mockRestore();
});

test("whoever does something else stays there when a world comes back", async () => {
  backups = [backup("a.zip", { world: null, name: "Old island" })];
  const view = await open();
  await press(`Restore: Old island, ${WHEN}`);
  await view.now({ tasks: [task("restoreWorld")] });
  screen.getByRole("link", { name: "Oakridge" }).focus();
  worlds = [world("Old island"), world("Oakridge")];
  await view.now({ tasks: [task("restoreWorld", { type: "finished" }, { ending: 1 })] });
  expect(document.activeElement).toBe(screen.getByRole("link", { name: "Oakridge" }));
});

test("work that goes on is shown to whoever comes to the tab, with how it ends", async () => {
  backups = [backup("a.zip", { world: null, name: "Old island" })];
  const view = await open(1, { tasks: [task("restoreWorld")] });
  screen.getByText("Restoring 40%");
  // What goes on is no old news.
  await comeBack();
  await view.now({ tasks: [task("restoreWorld", { type: "finished" }, { stage: "The world is back", ending: 1 })] });
  screen.getByText("The world is back");
  await comeBack();
  expect(screen.queryByText("The world is back")).toBeNull();
});

test("why something failed is still there when the player comes back", async () => {
  const view = await open();
  await press("Back up Oakridge");
  await view.now({ tasks: [task("backUpWorld")] });
  await view.now({ tasks: [task("backUpWorld", { type: "failed", error }, { ending: 1 })] });
  await comeBack();
  screen.getByText(error.message);
});

test("work of another instance is not shown", async () => {
  const other = { instance: { id: "other", work: "restoreWorld" as const, project: "a.zip" } };
  backups = [backup("a.zip", { world: null })];
  const view = await open(1, { tasks: [task("restoreWorld", { type: "running" }, other)] });
  expect(screen.queryByText("Restoring 40%")).toBeNull();
  await view.now({ tasks: [task("restoreWorld", { type: "finished" }, { ...other, stage: "The world is back", ending: 1 })] });
  expect(screen.queryByText("The world is back")).toBeNull();
});

test("the details lead to the world that came back beside this one", async () => {
  backups = [backup("a.zip")];
  const view = await open(1, { folder: "Oakridge" });
  await press(`Restore: Made by you, ${WHEN}`);
  await press("Restore");
  await view.now({ tasks: [task("restoreWorld")] });
  worlds = [world("Oakridge"), world("Oakridge", { folder: "Oakridge (1)" })];
  await view.now({ tasks: [task("restoreWorld", { type: "finished" }, { stage: "The world is back", ending: 1 })] });
  expect(screen.getByRole("link", { name: "Show the restored world" }).getAttribute("href")).toBe("#/instance/pvp/worlds/Oakridge%20(1)");
  // It goes with the next news, and a world that turns up beside a backup is not the one that came back.
  begun = { type: "task", data: 2 };
  await press("Back up Oakridge");
  worlds = [...worlds, world("Of the game")];
  await view.now({ tasks: [task("backUpWorld", { type: "finished" }, { id: 2, stage: "The backup is ready", ending: 2 })] });
  screen.getByText("The backup is ready");
  expect(screen.queryByRole("link", { name: "Show the restored world" })).toBeNull();
});

test("without worlds the backups of the deleted ones are still there", async () => {
  worlds = [];
  backups = [backup("a.zip", { world: null })];
  await open(0);
  screen.getByText(/^No worlds yet\./);
  expect(listed()).toHaveLength(1);
});

test("the details of a world have its backups", async () => {
  worlds = [world("Oakridge", { savedIn: { version: "1.21.4", age: "older" } }), world("Mine")];
  backups = [
    backup("a.zip"),
    backup("b.zip", { reason: "beforeRestore", size: 1024 * 1024 }),
    backup("c.zip", { reason: "other" }),
    backup("f.zip", { reason: "beforeOtherVersion" }),
    backup("g.zip", { reason: "beforeModsGone" }),
    backup("d.zip", { world: "Mine" }),
    backup("e.zip", { world: null }),
  ];
  const view = await open(2);
  expect(screen.getByRole("link", { name: "Oakridge" }).getAttribute("href")).toBe("#/instance/pvp/worlds/Oakridge");
  await choose("More for Oakridge", "Details");
  expect(window.location.hash).toBe("#/instance/pvp/worlds/Oakridge");
  await view.now({ folder: "Oakridge" });
  expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Oakridge" }));
  expect(screen.queryByRole("table")).toBeNull();
  screen.getByText(/^Saved in 1\.21\.4\./);
  expect(listed()).toEqual([`Made by you, ${WHEN}`, `Before you restored a backup, ${WHEN}`, `Made ${WHEN}`, `Before you played with another version, ${WHEN}`, `Before you played without some of its mods, ${WHEN}`]);
  screen.getByText("849 MB");
  await press("Back up Oakridge");
  expect(did).toEqual([["back_up_world", { instance: "pvp", folder: "Oakridge" }]]);
  await view.now({ folder: undefined });
  expect(document.activeElement).toBe(screen.getByRole("link", { name: "Oakridge" }));
});

test("a world without a backup says so", async () => {
  await open(1, { folder: "Oakridge" });
  screen.getByText("There is no backup of this world yet.");
});

test("a backup becomes a new world, or takes the place of the one that is there", async () => {
  backups = [backup("a.zip")];
  const view = await open(1, { folder: "Oakridge" });
  await press(`Restore: Made by you, ${WHEN}`);
  screen.getByText(`This is the world as it was on ${WHEN}.`);
  expect(screen.getByRole<HTMLInputElement>("radio", { name: /^As a new world/ }).checked).toBe(true);
  await press("Restore");
  expect(did.at(-1)).toEqual(["restore_world", { instance: "pvp", file: "a.zip", to: "new" }]);
  await view.now({ folder: "Oakridge", tasks: [task("restoreWorld")] });
  screen.getByRole("button", { name: "Restoring 40%: Oakridge. Open tasks" });
  await view.now({ folder: "Oakridge", tasks: [task("restoreWorld", { type: "finished" }, { ending: 1 })] });
  await press(`Restore: Made by you, ${WHEN}`);
  fireEvent.click(screen.getByRole("radio", { name: /^Replace the world/ }));
  await press("Restore");
  expect(did.at(-1)).toEqual(["restore_world", { instance: "pvp", file: "a.zip", to: "replace" }]);
});

test("a backup goes to the recycle bin after a question", async () => {
  backups = [backup("a.zip"), backup("b.zip", { reason: "other" })];
  await open(1, { folder: "Oakridge" });
  await choose(`More for Made by you, ${WHEN}`, "Show in folder");
  await choose(`More for Made by you, ${WHEN}`, "Delete");
  screen.getByText(`The backup of Oakridge from ${WHEN} goes to the recycle bin. You can get it back from there.`);
  refusal = error;
  await press("Delete");
  screen.getByText(error.message);
  refusal = undefined;
  backups = [backup("b.zip", { reason: "other" })];
  await press("Delete");
  const asked = ["delete_world_backup", { instance: "pvp", file: "a.zip" }];
  expect(did).toEqual([["show_backups_folder", { instance: "pvp" }], asked, asked]);
  screen.getByText("The backup is in the recycle bin");
  expect(listed()).toEqual([`Made ${WHEN}`]);
  expect(document.activeElement).toBe(screen.getByRole("group", { name: `Made ${WHEN}` }));
});

test("a world that is deleted from its details leads back to the list", async () => {
  window.location.hash = "#/instance/pvp/worlds/Oakridge";
  const view = await open(1, { folder: "Oakridge" });
  await choose("More for Oakridge", "Delete");
  await press("Delete");
  expect(window.location.hash).toBe("#/instance/pvp/worlds");
  await view.now({ folder: undefined, tasks: [task("deleteWorld", { type: "failed", error }, { ending: 1 })] });
  screen.getByText(error.message);
});

test("the details of a world that is not there lead to the list", async () => {
  window.location.hash = "#/instance/pvp/worlds/Gone";
  await open(1, { folder: "Gone" });
  expect(window.location.hash).toBe("#/instance/pvp/worlds");
});

test("backups that cannot be read hide no world", async () => {
  backups = error;
  await open();
  screen.getByText(error.message);
  expect(rows()).toHaveLength(1);
  backups = [];
  await press("Try again");
  expect(screen.queryByText(error.message)).toBeNull();
});
