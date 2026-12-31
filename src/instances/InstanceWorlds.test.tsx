import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CoreError, World } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { day } from "../text/day";
import { InstanceWorlds } from "./InstanceWorlds";

/** What the core has, and why it shows no folder, when it does not. */
let worlds: World[] | CoreError;
let refusal: CoreError | undefined;
let shown: string[];
let icons: ReturnType<typeof iconsInTests>;

const PLAYED = 1_797_518_200;
const world = (name: string, more: Partial<World> = {}): World => ({ folder: name, name, mode: "survival", lastPlayed: PLAYED, size: 1536 * 1024 * 1024, savedIn: null, fault: null, picture: null, ...more });
const error: CoreError = { code: "storage", message: "MC Launcher cannot read the folder." };

beforeEach(() => {
  worlds = [world("Oakridge")];
  refusal = undefined;
  shown = [];
  icons = iconsInTests({ Oakridge: { picture: "data:image/png;base64,AA" } });
  mockIPC((command, args) => {
    if (command === "icons") return icons.answer(args);
    if (command === "worlds") {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
      if ("code" in worlds) throw worlds;
      return worlds;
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
const open = async (count = 1) => {
  const view = render(<InstanceWorlds id="pvp" ending="" count={count} />);
  await settled();
  return view;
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
  const older = "Minecraft converts it for good when you open it.";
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
    ["BrokenIts file level.dat is damaged or missing. Minecraft may offer to repair it.", "", "", "2.0 KB"],
    ["HeldIts file level.dat cannot be read. Another program may be using it.", "", "", "2.0 KB"],
  ]);
});

test("two worlds with one name are told apart by their folders", async () => {
  worlds = [world("New World"), world("New World", { folder: "New World (1)" }), world("Other")];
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

test("the menu of a world shows its folder, or why not", async () => {
  worlds = [world("New World"), world("New World", { folder: "New World (1)" })];
  await open();
  const show = async () => {
    fireEvent.click(screen.getAllByRole("button", { name: "More for New World" })[1]!);
    await settled(() => void fireEvent.click(screen.getByRole("menuitem", { name: "Show in folder" })));
  };
  refusal = { ...error, message: "This world is not there any more." };
  await show();
  screen.getByText("This world is not there any more.");
  refusal = undefined;
  await show();
  expect(shown).toEqual(["pvp/New World (1)"]);
  expect(screen.queryByText("This world is not there any more.")).toBeNull();
});

test("an instance without worlds says how one gets here", async () => {
  worlds = [];
  await open(0);
  screen.getByText("No worlds yet. A world that you create in the game appears here.");
  expect(screen.queryByRole("table")).toBeNull();
  // The player has made one in the game.
  worlds = [world("Mine")];
  await comeBack();
  expect(rows()).toHaveLength(1);
});

test("the worlds are looked at again when a game has ended", async () => {
  const view = await open();
  worlds = [world("Oakridge"), world("Mine")];
  await settled(() => view.rerender(<InstanceWorlds id="pvp" ending="1" count={1} />));
  expect(rows()).toHaveLength(2);
});

test("a folder that cannot be read is said, and can be looked at again", async () => {
  worlds = error;
  await open(2);
  screen.getByText("MC Launcher cannot read the folder.");
  expect(screen.queryByText(/No worlds yet/)).toBeNull();
  worlds = [world("Oakridge")];
  await settled(() => void fireEvent.click(screen.getByRole("button", { name: "Try again" })));
  expect(rows()).toHaveLength(1);
  expect(screen.queryByText("MC Launcher cannot read the folder.")).toBeNull();
});
