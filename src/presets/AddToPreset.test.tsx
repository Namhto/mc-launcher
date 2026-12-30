import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import type { CoreError, FoundMod, ModSearch, PresetSeen } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { AddToPreset } from "./AddToPreset";
import { NO_JAVA } from "./java-in-tests";

const mine: PresetSeen = { id: "mine", name: "My mods", description: "", builds: "release", java: NO_JAVA, entries: [{ project: "Iris", kind: "mod", short: "iris" }, { project: "Lamps", kind: "datapack", short: "lamps" }] };
const mod = (name: string): FoundMod => ({ id: name, name, summary: `What ${name} does.`, downloads: 1, categories: [], stage: null });

let presets: PresetSeen[];
let mods: FoundMod[];
let added: unknown[];
let refusal: CoreError | undefined;
let searches: [string | null, ModSearch][];
/** How many that fit are in the preset, as the core says. */
let found: number;

beforeEach(() => {
  presets = [mine];
  mods = [mod("Iris"), mod("Lamps")];
  added = [];
  refusal = undefined;
  searches = [];
  found = 0;
  const icons = iconsInTests();
  mockIPC((command, args) => {
    if (command === "icons") return icons.answer(args);
    if (command === "presets") return { all: presets, unusable: [] };
    if (command === "find_mods") {
      const { instance, wanted } = args as { instance: string | null; wanted: ModSearch };
      searches.push([instance, wanted]);
      return { mods, total: mods.length, leftOut: 0, there: found };
    }
    if (command !== "add_to_preset") return null;
    added.push(args);
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
    if (refusal) throw refusal;
    const { project } = args as { project: string };
    presets = [{ ...mine, entries: [...mine.entries, { project, kind: "mod", short: project }] }];
    return presets[0];
  });
});

/** Does it, and waits for what comes of it. */
const settled = (action: () => unknown) =>
  act(async () => {
    action();
    await Promise.resolve();
  });
const open = async () => {
  render(<AddToPreset id="mine" heading={createRef()} />);
  await screen.findByText("What Lamps does.");
};
const add = (name: string) => settled(() => fireEvent.click(screen.getByRole("button", { name: `Add ${name}` })));

test("every mod is offered, for no version of the game, and those that are there say so", async () => {
  await open();

  expect(searches).toEqual([[null, { words: "", categories: [], order: "downloads", page: 0, unfinished: false, without: ["Iris"] }]]);
  expect(screen.getByRole("link", { name: "My mods" }).getAttribute("href")).toBe("#/preset/mine/mods");
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Not already added" }).checked).toBe(true);
  // A build is chosen later, so there is nothing to say about one.
  expect(screen.queryByText("Betas and alphas too")).toBeNull();
  // Lamps is there as a data pack only.
  expect(screen.getAllByText("Added")).toHaveLength(1);
  expect(screen.queryByRole("button", { name: "Add Iris" })).toBeNull();

  await add("Lamps");
  expect(added).toEqual([{ preset: "mine", project: "Lamps" }]);
  expect(screen.getAllByText("Added")).toHaveLength(2);
});

test("a mod that cannot be added says why, and can be tried again", async () => {
  await open();
  refusal = { code: "storage", message: "The disk is full." };
  await add("Lamps");
  screen.getByText("The disk is full.");

  refusal = undefined;
  await add("Lamps");
  expect(screen.queryByText("The disk is full.")).toBeNull();
  expect(screen.getAllByText("Added")).toHaveLength(2);
});

test("into a preset that is gone nothing can be added", async () => {
  presets = [];
  await open();
  await screen.findByText("This preset is not there any more.");
  await add("Lamps");
  expect(added).toEqual([]);
});

test("a preset that goes meanwhile is said to be gone once", async () => {
  await open();
  presets = [];
  refusal = { code: "invalidInput", message: "This preset is not there any more." };
  await add("Lamps");
  await waitFor(() => expect(screen.getAllByText("This preset is not there any more.")).toHaveLength(1));
  expect(added).toHaveLength(1);
});

test("a search without a match does not speak of an instance", async () => {
  mods = [];
  render(<AddToPreset id="mine" heading={createRef()} />);
  await screen.findByText("No mod fits what you are looking for.");
});

test("whoever looks for a mod that the preset has reads so, and gets to it", async () => {
  mods = [];
  found = 1;
  render(<AddToPreset id="mine" heading={createRef()} />);
  await screen.findByText("1 mod that fits is in the preset already.");
  mods = [mod("Iris")];
  found = 0;
  fireEvent.click(screen.getByRole("button", { name: "Show added mods" }));
  await screen.findByText("What Iris does.");
  expect(searches.at(-1)![1].without).toEqual([]);
  screen.getByText("Added");
});
