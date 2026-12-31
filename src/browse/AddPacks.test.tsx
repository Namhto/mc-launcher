import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import type { Begun, CoreError, FoundPack, FoundPacks, Instance, PackKind, PackSearch, Task } from "../core/bindings";
import { hideIris, isIrisHidden } from "../instances/hiddenIris";
import { iconsInTests } from "../parts/icons-in-tests";
import { AddPacks } from "./AddPacks";

const instance: Instance = {
  id: "pvp",
  name: "PvP",
  game: { version: "1.8.9", type: "release" },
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
};
const pack = (name: string, more: Partial<FoundPack> = {}): FoundPack => ({
  id: name,
  name,
  summary: `What ${name} looks like.`,
  categories: [],
  stage: "release",
  size: 4 * 1024 * 1024,
  newestFor: null,
  isTooOld: false,
  ...more,
});

let answer: (wanted: PackSearch) => FoundPacks | CoreError;
let asked: PackSearch[];
/** The packs that are in the instance, those that were begun, and what comes of that. */
let there: string[];
let begun: string[];
let begins: Begun | CoreError;
/** The kind of packs that each command was about. */
let kinds: PackKind[];

function fail(answer: unknown): never {
  throw answer;
}

let hasIris: boolean;
beforeEach(() => {
  hasIris = false;
  asked = [];
  kinds = [];
  there = [];
  begun = [];
  begins = { type: "task", data: 7 };
  answer = ({ page }) => ({ packs: [pack(`Pack ${page + 1}`)], total: 2306, there: 0, older: 0 });
  const icons = iconsInTests();
  mockIPC((command, args) => {
    if (command === "tasks") return [];
    if (command === "icons") return icons.answer(args);
    if (command === "instance") return instance;
    if (command === "has_iris") return hasIris;
    if (["packs_there", "install_pack", "find_packs"].includes(command)) kinds.push((args as { kind: PackKind }).kind);
    if (command === "packs_there") return there;
    if (command === "install_pack") {
      begun.push((args as { project: string }).project);
      return "code" in begins ? fail(begins) : begins;
    }
    if (command !== "find_packs") return null;
    const { wanted } = args as { wanted: PackSearch };
    asked.push(wanted);
    const given = answer(wanted);
    return "code" in given ? fail(given) : given;
  }, { shouldMockEvents: true });
});

const open = (kind: PackKind = "resource") => render(<AddPacks id="pvp" kind={kind} heading={createRef()} />);
const button = (name: string) => screen.getByRole("button", { name });
const box = (name: string) => screen.getByRole<HTMLInputElement>("checkbox", { name });
const last = () => asked[asked.length - 1];
const usual: PackSearch = { words: "", categories: [[], []], order: "downloads", page: 0, older: false, without: [] };
const send = (more: Partial<Task>, work: "packs" | "updatePacks" = "packs") => {
  const data: Task = { id: 7, title: "", instance: { id: "pvp", work, project: "Pack 1" }, state: { type: "running" }, stage: "", percent: null, doneBytes: null, totalBytes: null, ended: null, ending: null, ...more };
  return act(() => emit("core-event", { type: "task", data }));
};

test("the packs for the instance are there with what helps to choose", async () => {
  answer = () => ({
    packs: [pack("Stone and Timber", { categories: ["vanilla-like", "16x"] }), pack("Early", { stage: "beta", categories: ["simplistic", "8x-", "512x+"] })],
    total: 2306,
    there: 0,
    older: 0,
  });
  open();
  await screen.findByText("Stone and Timber");

  expect(asked).toEqual([usual]);
  expect(screen.getByRole("heading", { level: 1 }).textContent).toContain("Browse resource packs");
  expect(screen.getByText("What Stone and Timber looks like.")).toBeTruthy();
  expect(screen.getByText("Vanilla-like · 16x · 4.0 MB")).toBeTruthy();
  expect(screen.getByText("Simple · 8x or less · 512x or more · 4.0 MB")).toBeTruthy();
  expect(screen.getByText("Beta")).toBeTruthy();
  expect(screen.getByText("1 to 10 of 2,306")).toBeTruthy();
  expect(screen.getByRole("searchbox").getAttribute("aria-label")).toBe("Search 2,306 resource packs on Modrinth");
  const back = await screen.findByRole("link", { name: "PvP" });
  expect(back.getAttribute("href")).toBe("#/instance/pvp/resource-packs");
  expect(screen.getByText("A new pack goes to the top of the list and is turned on.")).toBeTruthy();
});

test("in a version that uses one pack at a time, the player reads where to choose it", async () => {
  instance.packInGame = true;
  open();
  await screen.findByText("This game version uses one pack at a time. Choose a new one in the game, under Options.");
  expect(screen.queryByText(/is turned on/)).toBeNull();
  instance.packInGame = false;
});

test("the styles and the resolutions narrow the list together", async () => {
  open();
  await screen.findByText("Pack 1");
  const filters = within(screen.getByRole("complementary", { name: "Filters" }));
  const boxes = filters.getAllByRole("checkbox").map((one) => one.closest("label")!.textContent);
  expect(boxes).toEqual(["Vanilla-like", "Realistic", "Simple", "Themed", "16x or less", "32x", "64x", "128x or more", "Not already installed", "Packs for other versions too"]);

  fireEvent.click(button("Next"));
  await screen.findByText("Pack 2");
  fireEvent.click(box("Realistic"));
  await waitFor(() => expect(last()).toEqual({ ...usual, categories: [["realistic"], []] }));
  const all = { "16x or less": ["8x-", "16x"], "32x": ["32x", "48x"], "64x": ["64x"], "128x or more": ["128x", "256x", "512x+"] };
  for (const [name, resolutions] of Object.entries(all)) {
    fireEvent.click(box(name));
    await waitFor(() => expect(last()).toEqual({ ...usual, categories: [["realistic"], resolutions] }));
    fireEvent.click(box(name));
  }
  fireEvent.click(box("32x"));
  fireEvent.click(box("64x"));
  await waitFor(() => expect(last()!.categories).toEqual([["realistic"], ["32x", "48x", "64x"]]));

  // Nothing fits, and one button clears both.
  answer = ({ categories }) => ({ packs: categories[0]!.length > 0 ? [] : [pack("Pack 1")], total: categories[0]!.length > 0 ? 0 : 2306, there: 0, older: 0 });
  fireEvent.click(box("Themed"));
  await screen.findByText("No resource pack fits what you are looking for.");
  fireEvent.click(button("Show all resource packs"));
  await waitFor(() => expect(last()).toEqual(usual));
  expect(box("32x").checked).toBe(false);
});

test("older packs come when the player wants them, and each says what it is for", async () => {
  answer = ({ older, page }) =>
    older
      ? { packs: [pack("Old Library", { newestFor: "1.20.4", categories: ["32x"] }), pack("Ruin", { newestFor: "1.8.9", isTooOld: true })], total: 9000, there: 0, older: 0 }
      : { packs: [pack(`Pack ${page + 1}`)], total: 30, there: 0, older: 7 };
  open();
  await screen.findByText("7 more that fit are made for other game versions.");
  fireEvent.click(button("Next"));
  await screen.findByText("Pack 2");

  // They are another list, which begins at its first page.
  fireEvent.click(button("Show packs for other versions"));
  // It stands out from what the pack is like.
  expect((await screen.findByText("Newest is for 1.20.4")).className).toBe("browse-warning");
  // All of it is one line, and each child of the row's line is one.
  expect(screen.getByText("Newest is for 1.20.4").parentElement!.textContent).toBe("Newest is for 1.20.4 · 32x · 4.0 MB");
  expect(screen.getByText("Too old · Newest is for 1.8.9").className).toBe("browse-warning");
  expect(last()).toEqual({ ...usual, older: true });
  expect(box("Packs for other versions too").checked).toBe(true);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Resource packs" }));

  // It can be installed all the same.
  fireEvent.click(button("Install Old Library"));
  await waitFor(() => expect(begun).toEqual(["Old Library"]));
});

test("when only packs for other versions fit, the line says so", async () => {
  answer = ({ older }) => (older ? { packs: [pack("Old Library")], total: 1, there: 0, older: 0 } : { packs: [], total: 0, there: 0, older: 1 });
  open();
  await screen.findByText("No resource pack for this game version fits. 1 that is made for another one does.");
  fireEvent.click(button("Show packs for other versions"));
  await screen.findByText("What Old Library looks like.");
});

test("one press installs a pack, and the button follows it", async () => {
  open();
  await screen.findByText("Pack 1");
  fireEvent.click(button("Install Pack 1"));
  await waitFor(() => expect(begun).toEqual(["Pack 1"]));
  await send({ percent: 40 });
  expect(screen.getByRole("button", { name: "Adding 40%: Pack 1. Open tasks" })).toBeTruthy();
  await send({ state: { type: "failed", error: { code: "network", message: "Modrinth is busy." } } });
  expect(screen.getByText("Modrinth is busy.")).toBeTruthy();

  begins = { code: "storage", message: "It is gone." };
  fireEvent.click(button("Install Pack 1"));
  await screen.findByText("It is gone.");
  begins = { type: "task", data: 7 };
  fireEvent.click(button("Install Pack 1"));
  await waitFor(() => expect(begun).toHaveLength(3));
  there = ["Pack 1"];
  await send({ state: { type: "finished" } });
  expect(screen.getByText("Installed")).toBeTruthy();
  // The row stays until the list begins anew.
  expect(asked).toHaveLength(1);
  fireEvent.click(box("32x"));
  await waitFor(() => expect(last()!.without).toEqual(["Pack 1"]));
});

test("the update of a pack is not its install", async () => {
  there = ["Pack 1"];
  open();
  await screen.findByText("Pack 1");
  expect(asked[0]!.without).toEqual(["Pack 1"]);
  await send({ percent: 40 }, "updatePacks");
  expect(screen.queryByText(/^Adding/)).toBeNull();
  expect(screen.getByText("Installed")).toBeTruthy();
});

test("a pack that is installed is not in the list, and a search says so", async () => {
  there = ["Stones"];
  answer = ({ without }) => (without.length > 0 ? { packs: [], total: 0, there: 1, older: 0 } : { packs: [pack("Stones")], total: 1, there: 0, older: 0 });
  open();
  await screen.findByText("1 resource pack that fits is installed already.");
  fireEvent.click(button("Show installed packs"));
  await screen.findByText("What Stones looks like.");
  expect(box("Not already installed").checked).toBe(false);
  expect(screen.getByText("Installed")).toBeTruthy();
});

test("a game version without packs says so, and leads back to the instance", async () => {
  answer = () => ({ packs: [], total: 0, there: 0, older: 0 });
  open();
  await screen.findByText("Modrinth has no resource packs for this game version yet.");
  fireEvent.click(button("Back to the instance"));
  expect(window.location.hash).toBe("#/instance/pvp/resource-packs");
});

test("shader packs are looked for by their style and the graphics card", async () => {
  answer = () => ({
    packs: [
      pack("Mist", { categories: ["realistic", "semi-realistic", "low", "medium", "high"] }),
      pack("Dream", { categories: ["fantasy", "screenshot"], newestFor: "26.3" }),
    ],
    total: 2,
    there: 0,
    older: 0,
  });
  open("shader");
  await screen.findByText("What Mist looks like.");
  // Each is said once, and of the graphics cards the weakest one alone.
  expect(screen.getByText("Realistic · Any graphics card · 4.0 MB")).toBeTruthy();
  expect(screen.getByText(/26\.3/).parentElement!.textContent).toContain("Fantasy · Strong graphics card · 4.0 MB");
  expect(screen.getByText("Without Iris the game ignores a new pack.")).toBeTruthy();
  expect(screen.getByRole("link", { name: "See what this instance needs" }).getAttribute("href")).toBe("#/instance/pvp/shader-packs");
  expect(screen.getByText("For this instance. Shader packs need the mod Iris.")).toBeTruthy();
  // Somebody who has put the notice away gets it back.
  hideIris("pvp");
  fireEvent.click(screen.getByRole("link", { name: "See what this instance needs" }));
  expect(isIrisHidden("pvp")).toBe(false);
  hasIris = true;
  fireEvent(window, new Event("focus"));
  expect(await screen.findByText("For this instance, with Iris")).toBeTruthy();
  expect(screen.getByText("A new pack becomes the one in use. The others stay in the list.")).toBeTruthy();
  expect(screen.getByRole("link", { name: /PvP/ }).getAttribute("href")).toBe("#/instance/pvp/shader-packs");

  const filters = within(screen.getByRole("complementary", { name: "Filters" }));
  const boxes = filters.getAllByRole("checkbox").map((one) => one.closest("label")!.textContent);
  expect(boxes).toEqual(["Vanilla-like", "Realistic", "Fantasy", "Cartoon", "Any", "Medium", "Strong", "Not already installed", "Packs for other versions too"]);
  const all = {
    "Vanilla-like": [["vanilla-like"], []],
    Realistic: [["realistic", "semi-realistic"], []],
    Fantasy: [["fantasy"], []],
    Cartoon: [["cartoon"], []],
    Any: [[], ["potato", "low"]],
    Medium: [[], ["potato", "low", "medium"]],
    Strong: [[], ["potato", "low", "medium", "high", "screenshot"]],
  };
  for (const [name, categories] of Object.entries(all)) {
    fireEvent.click(box(name));
    await waitFor(() => expect(last()).toEqual({ ...usual, categories }));
    fireEvent.click(box(name));
  }

  // What two boxes share is asked for once.
  fireEvent.click(box("Any"));
  fireEvent.click(box("Medium"));
  await waitFor(() => expect(last()!.categories).toEqual([[], ["potato", "low", "medium"]]));

  fireEvent.click(button("Install Mist"));
  await waitFor(() => expect(begun).toEqual(["Mist"]));
  expect(new Set(kinds)).toEqual(new Set(["shader"]));
});
