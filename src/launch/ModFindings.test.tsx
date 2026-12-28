import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { CoreError, FaultyMod, ModFinding, Task } from "../core/bindings";
import { ModFindings } from "./ModFindings";

const mod = (name: string, version = "1.0"): FaultyMod => ({ file: `${name.toLowerCase()}-${version}.jar`, name, version });
const finding = (problem: ModFinding["problem"], other: string, mods: FaultyMod[], more: Partial<ModFinding> = {}): ModFinding => ({
  problem,
  other,
  mods,
  off: null,
  project: null,
  ...more,
});

/** What the core answers, and what it was asked to do. */
let findings: ModFinding[] | CoreError;
let changed: CoreError | undefined;
let done: unknown[];
let removals: number;
let tryAgain: ReturnType<typeof vi.fn<(despite?: boolean) => void>>;

function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  findings = [];
  changed = undefined;
  done = [];
  removals = 0;
  tryAgain = vi.fn();
  mockIPC(
    (command, asked) => {
      if (command === "mod_findings") return Array.isArray(findings) ? findings : fail(findings);
      if (command === "mod_removal") return { libraries: [], unknown: [] };
      if (command === "mods_there" || command === "tasks") return [];
      if (command === "plan_mod") return { name: "Glass", brings: [], turnsOn: [], problems: [], isThere: false };
      if (command === "add_mod" || command === "change_mods") done.push([command, asked]);
      if (command === "change_mods" && changed) fail(changed);
      return command === "add_mod" ? { type: "task", data: 7 } : null;
    },
    { shouldMockEvents: true },
  );
});

const wait = () => act(() => new Promise((ready) => setTimeout(ready, 5)));
async function open(found: ModFinding[] | CoreError) {
  findings = found;
  render(<ModFindings id="modded" tryAgain={tryAgain} onRemoved={() => (removals += 1)} />);
  await wait();
}
const press = async (name: string) => {
  const button = screen.getByRole("button", { name });
  button.focus();
  fireEvent.click(button);
  await wait();
};
const line = () => screen.getByRole("listitem");
const buttons = () => within(line()).getAllByRole("button").map((button) => button.getAttribute("aria-label") ?? button.textContent);

test.each<[ModFinding, string, string[]]>([
  [finding("missing", "Glass", [mod("Lights")]), "Glass is missing. It is needed by Lights.", ["Turn off Lights"]],
  [
    finding("missing", "Glass", [mod("Lights"), mod("Lamps")], { project: "glass" }),
    "Glass is missing. It is needed by Lights, Lamps.",
    ["Install Glass", "Turn off Lights, Lamps"],
  ],
  [finding("missing", "Glass", [mod("Lights")], { off: "glass.jar.disabled" }), "Glass is turned off. It is needed by Lights.", ["Turn on Glass", "Turn off Lights"]],
  [finding("otherBuild", "Glass", [mod("Lights")]), "Lights needs another version of Glass.", ["Turn off Lights", "Remove Lights"]],
  [finding("together", "Glass", [mod("Lights"), mod("Glass")]), "Lights and Glass do not work together.", ["Turn off Lights", "Turn off Glass"]],
  [finding("otherGame", "26.4.1", [mod("Lights")]), "Lights is not made for Minecraft 26.4.1.", ["Turn off Lights", "Remove Lights"]],
  [
    finding("otherLoader", "0.20.1", [mod("Lights")]),
    "Lights does not work with Fabric Loader 0.20.1. You can also choose another one in the settings of the instance.",
    ["Turn off Lights", "Remove Lights"],
  ],
  [finding("twice", "Lights", [mod("Lights", "1.0"), mod("Lights", "2.0")]), "Lights is there twice, in version 1.0 and in version 2.0.", ["Remove version 1.0"]],
  [finding("twice", "Lights", [mod("Lights"), mod("Lights")]), "Lights is there twice.", ["Remove Lights"]],
  [finding("twice", "Lamps", [mod("Lights"), mod("Lamps")]), "Lights and Lamps count as the same mod, and the game takes only one of them.", ["Remove Lights"]],
])("each finding says what is wrong and offers what helps: %#", async (found, words, offered) => {
  await open([found]);

  expect(within(line()).getByText(words)).toBeTruthy();
  expect(buttons()).toEqual(offered);
});

test("what helped takes the finding away, and the keyboard stays with the rest", async () => {
  await open([finding("missing", "Glass", [mod("Lights"), mod("Lamps")])]);

  findings = [];
  await press("Turn off Lights, Lamps");

  expect(done).toEqual([["change_mods", { instance: "modded", files: ["lights-1.0.jar", "lamps-1.0.jar"], change: "turnOff" }]]);
  screen.getByText("Your mods fit now.");
  expect(document.activeElement).toBe(screen.getByRole("group", { name: "Mods that do not fit" }));
  expect(screen.queryByRole("button", { name: "Start anyway" })).toBeNull();
  await press("Try again");
  expect(tryAgain).toHaveBeenCalledExactlyOnceWith();
});

test("a library that is off is turned on, and a mod is removed after a question", async () => {
  await open([finding("missing", "Glass", [mod("Lights")], { off: "glass.jar.disabled" }), finding("otherGame", "26.4.1", [mod("Lamps")])]);

  await press("Turn on Glass");
  await press("Remove Lamps");
  fireEvent.click(within(screen.getByRole("dialog", { name: "Remove Lamps?" })).getByRole("button", { name: "Remove" }));
  await wait();

  expect(done).toEqual([
    ["change_mods", { instance: "modded", files: ["glass.jar.disabled"], change: "turnOn" }],
    ["change_mods", { instance: "modded", files: ["lamps-1.0.jar"], change: "remove" }],
  ]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(removals).toBe(1);
});

test("a library is installed, and the mods are looked at again when it has come", async () => {
  await open([finding("missing", "Glass", [mod("Lights")], { project: "glass" })]);

  await press("Install Glass");
  expect(done).toEqual([["add_mod", { instance: "modded", project: "glass", despite: false }]]);
  findings = [];
  const ended = { id: 7, instance: { id: "modded", work: "mods", project: "glass" }, state: { type: "finished" }, stage: "Added" } as Task;
  await act(() => emit("core-event", { type: "task", data: ended }));
  await wait();

  screen.getByText("Your mods fit now.");
});

test("the player can start all the same", async () => {
  await open([finding("otherGame", "26.4.1", [mod("Lights")])]);

  await press("Start anyway");

  expect(tryAgain).toHaveBeenCalledExactlyOnceWith(true);
});

test("what could not be done is said, and so is a look that did not work", async () => {
  await open([finding("otherGame", "26.4.1", [mod("Lights")])]);
  changed = { code: "storage", message: "The file is in use." };

  await press("Turn off Lights");
  screen.getByText("The file is in use.");
  expect(screen.getAllByRole("listitem")).toHaveLength(1);

  findings = { code: "storage", message: "The folder cannot be read." };
  await act(() => window.dispatchEvent(new Event("focus")));
  await wait();
  screen.getByText("The folder cannot be read.");
});
