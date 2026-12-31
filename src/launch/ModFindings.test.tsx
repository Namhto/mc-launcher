import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { CoreError, FaultyMod, ModFinding, ModPlan, Task } from "../core/bindings";
import { ModFindings } from "./ModFindings";

const mod = (name: string, version = "1.0"): FaultyMod => ({ file: `${name.toLowerCase()}-${version}.jar`, name, version });
const finding = (problem: ModFinding["problem"], other: string, mods: FaultyMod[], more: Partial<ModFinding> = {}): ModFinding => ({
  problem,
  other,
  stopsTheGame: problem !== "twice" && problem !== "sameId",
  needs: problem === "missing" ? ["glass-lib"] : [],
  mods,
  isEither: false,
  off: null,
  project: null,
  ...more,
});

/** What the core answers, and what it was asked to do. */
let findings: ModFinding[] | CoreError;
/** What Modrinth knows about them besides. */
let known: ModFinding[] | CoreError | Promise<ModFinding[]> | undefined;
let changed: CoreError | undefined;
let planned: ModPlan;
let done: unknown[];
let removals: number;
let tryAgain: ReturnType<typeof vi.fn<(despite?: boolean) => void>>;

function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  findings = [];
  known = undefined;
  changed = undefined;
  planned = { name: "Glass", brings: [], turnsOn: [], replaces: [], problems: [], isThere: false };
  done = [];
  removals = 0;
  tryAgain = vi.fn();
  mockIPC(
    (command, asked) => {
      if (command === "mod_findings") {
        const answer = ((asked as { projects: boolean }).projects && known) || findings;
        return "code" in answer ? fail(answer) : answer;
      }
      if (command === "mod_removal") return { libraries: [], unknown: [], neededBy: [] };
      if (command === "mod_versions") return [{ id: "glass2", version: "2.0", stage: "release", published: 1_798_000_000, isThere: false }];
      if (command === "version_doubts") return { problems: [], findings: [] };
      if (command === "mods_there" || command === "tasks") return [];
      if (command === "plan_mod") return planned;
      if (["add_mod", "change_mods", "choose_version"].includes(command)) done.push([command, asked]);
      if (command === "change_mods" && changed) fail(changed);
      return ["add_mod", "choose_version"].includes(command) ? { type: "task", data: 7 } : null;
    },
    { shouldMockEvents: true },
  );
});

const wait = () => act(() => new Promise((ready) => setTimeout(ready, 5)));
async function open(found: ModFinding[] | CoreError, { hasStopped = true, isRunning = false } = {}) {
  findings = found;
  render(
    <ModFindings id="modded" hasStopped={hasStopped} isRunning={isRunning} onRemoved={() => (removals += 1)} onAsking={() => {}}>
      {(isLeft) => (
        <>
          <button onClick={() => tryAgain()}>Try again</button>
          {isLeft && <button onClick={() => tryAgain(true)}>Start anyway</button>}
        </>
      )}
    </ModFindings>,
  );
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
  [
    finding("otherBuild", "Glass", [mod("Lights")], { project: "glass" }),
    "Lights needs another version of Glass.",
    ["Choose another version of Glass", "Turn off Lights", "Remove Lights"],
  ],
  [finding("together", "Glass", [mod("Lights"), mod("Glass")]), "Lights and Glass do not work together.", ["Turn off Lights", "Turn off Glass"]],
  [finding("otherGame", "26.4.1", [mod("Lights")]), "Lights is not made for Minecraft 26.4.1.", ["Turn off Lights", "Remove Lights"]],
  [
    finding("otherLoader", "0.20.1", [mod("Lights")]),
    "Lights does not work with Fabric Loader 0.20.1. You can also choose another version of Fabric Loader in the settings of the instance, under More options.",
    ["Turn off Lights", "Remove Lights"],
  ],
  [finding("twice", "Lights", [mod("Lights", "1.0"), mod("Lights", "2.0")]), "Lights is there twice, in version 1.0 and in version 2.0. The game takes only one of them.", ["Remove Lights 1.0"]],
  [
    finding("twice", "Lights", [mod("Lights", "fast"), mod("Lights", "small")], { isEither: true }),
    "Lights is there twice, in version fast and in version small. The game takes only one of them.",
    ["Remove Lights fast", "Remove Lights small"],
  ],
  [finding("twice", "Lights", [mod("Lights"), mod("Lights")]), "Lights is there twice. The game takes only one of them.", ["Remove one copy of Lights"]],
  [
    finding("sameId", "Lamps", [mod("Lights"), mod("Lamps")], { isEither: true }),
    "Lights and Lamps count as the same mod. The game takes only one of them.",
    ["Remove Lights", "Remove Lamps"],
  ],
  [
    finding("missing", "Glass", [mod("Lights"), mod("Lamps"), mod("Fires")]),
    "Glass is missing. It is needed by Lights, Lamps, Fires.",
    ["Turn off these 3 mods: Lights, Lamps, Fires"],
  ],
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
  screen.getByText("The game can start with your mods now.");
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

  screen.getByText("The game can start with your mods now.");
});

test("what an installed library turns off stands beside it, and in the question before it", async () => {
  const words = "The Mist that is here is for another game version and will be turned off.";
  planned.replaces = ["Mist"];
  await open([finding("missing", "Glass", [mod("Lights")], { project: "glass" })]);
  expect(screen.queryByText(words)).toBeNull();
  await press("Install Glass");
  // The button that was pressed stays where it is.
  expect(within(line()).getByText(words).previousElementSibling!.className).toBe("launch-fixes");
  expect(done).toHaveLength(1);
  cleanup();

  planned.problems = [{ type: "unfinished", data: { needed: { project: "mist", name: "Mist" }, stage: "beta" } }];
  await open([finding("missing", "Glass", [mod("Lights")], { project: "glass" })]);
  await press("Install Glass");
  within(screen.getByRole("dialog")).getByText(words);
  expect(done).toHaveLength(1);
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

test("what is in the files is there at once, and what can be installed comes later", async () => {
  let answer: (all: ModFinding[]) => void = () => {};
  known = new Promise((ready) => (answer = ready));
  await open([finding("missing", "glass-lib", [mod("Lights")])]);
  screen.getByText("glass-lib is missing. It is needed by Lights.");
  // The place for Install is there from the start, and the keyboard stays where it is.
  expect(buttons()).toEqual(["Looking: glass-lib", "Turn off Lights"]);
  const turnOff = screen.getByRole("button", { name: "Turn off Lights" });
  turnOff.focus();

  const full = [finding("missing", "Glass", [mod("Lights")], { project: "glass" })];
  answer(full);
  await wait();
  expect(buttons()).toEqual(["Install Glass", "Turn off Lights"]);
  expect(document.activeElement).toBe(turnOff);

  // The next look says the same about the files, and nothing goes away meanwhile.
  known = new Promise(() => {});
  await act(() => window.dispatchEvent(new Event("focus")));
  await wait();
  expect(buttons()).toEqual(["Install Glass", "Turn off Lights"]);
});

test("without an answer of Modrinth the screen says why nothing can be installed, and asks again", async () => {
  known = { code: "network", message: "Modrinth does not answer." };
  await open([finding("missing", "glass-lib", [mod("Lights")])]);
  screen.getByText("MC Launcher could not find out what can be installed. Modrinth does not answer.");
  expect(buttons()).toEqual(["Install glass-lib", "Turn off Lights"]);
  await press("Install glass-lib");
  expect(done).toEqual([]);

  let answer: (all: ModFinding[]) => void = () => {};
  known = new Promise((ready) => (answer = ready));
  await press("Ask Modrinth again");
  // The same button says that it goes on.
  expect(document.activeElement?.textContent).toBe("Looking");
  expect(buttons()).toEqual(["Looking: glass-lib", "Turn off Lights"]);
  answer([finding("missing", "Glass", [mod("Lights")], { project: "glass" })]);
  await wait();
  expect(document.activeElement).toBe(screen.getByRole("group", { name: "Mods that do not fit" }));

  expect(buttons()).toEqual(["Install Glass", "Turn off Lights"]);
  expect(screen.queryByRole("button", { name: "Ask Modrinth again" })).toBeNull();
});

test("one of two files goes after a question that says that the other stays", async () => {
  await open([finding("twice", "Lights", [mod("Lights", "1.0"), mod("Lights", "2.0")])]);
  // The game starts with them, so nothing is in the way.
  screen.getByText("The game can start with your mods now.");
  expect(screen.queryByRole("alert", { name: "" })?.textContent ?? "").toBe("");
  expect(screen.queryByRole("button", { name: "Start anyway" })).toBeNull();

  await press("Remove Lights 1.0");
  const question = within(screen.getByRole("dialog", { name: "Remove Lights 1.0?" }));
  question.getByText("The other one stays.");
  fireEvent.click(question.getByRole("button", { name: "Remove" }));
  await wait();

  expect(done).toEqual([["change_mods", { instance: "modded", files: ["lights-1.0.jar"], change: "remove" }]]);
});

test("beside a game that started, only what does not fit is said, and that it is gone", async () => {
  await open([finding("twice", "Lights", [mod("Lights", "1.0"), mod("Lights", "2.0")])], { hasStopped: false, isRunning: true });
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  await press("Remove Lights 1.0");
  within(screen.getByRole("dialog")).getByText("Its file goes to the recycle bin once the game has ended.");

  findings = [];
  await act(() => window.dispatchEvent(new Event("focus")));
  await wait();
  screen.getByText("Your mods fit at the next start of the game.");
  expect(screen.queryByRole("listitem")).toBeNull();
});

test("a copy without a version is known by its file, and the keyboard stays when the last one is gone", async () => {
  const [one, other] = [{ ...mod("Lights", ""), file: "lights.jar" }, mod("Lights", "2.0")];
  await open([finding("twice", "Lights", [one, other], { isEither: true })], { hasStopped: false });
  screen.getByText("Lights is there twice. The game takes only one of them.");
  expect(buttons()).toEqual(["Remove Lights lights.jar", "Remove Lights 2.0"]);

  await press("Remove Lights 2.0");
  findings = [];
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }));
  await wait();
  expect(document.activeElement).toBe(screen.getByRole("group", { name: "Mods that do not fit" }));
});

test("the buttons of two files with the same version name the files", async () => {
  const [one, other] = [{ ...mod("Lights"), file: "lights.jar" }, { ...mod("Lights"), file: "lights (1).jar" }];
  await open([finding("twice", "Lights", [one, other], { isEither: true, stopsTheGame: true })]);
  expect(buttons()).toEqual(["Remove Lights lights.jar", "Remove Lights lights (1).jar"]);
});

test("two IDs that are in one project stay one finding, and nobody looks for them again", async () => {
  const [glass, panes] = ["glass-lib", "panes"].map((id) => finding("missing", id, [mod(id === "panes" ? "Fires" : "Lights")], { needs: [id] }));
  const both = finding("missing", "Glass", [mod("Lights"), mod("Fires")], { needs: ["glass-lib", "panes"], project: "glass" });
  known = [both];
  await open([glass!, panes!]);
  screen.getByText("Glass is missing. It is needed by Lights, Fires.");

  known = new Promise(() => {});
  await act(() => window.dispatchEvent(new Event("focus")));
  await wait();
  screen.getByText("Glass is missing. It is needed by Lights, Fires.");
  expect(screen.queryByRole("button", { name: /^Looking/ })).toBeNull();
  screen.getByRole("button", { name: "Install Glass" });
});

test("what is not found takes the keyboard only from its own button", async () => {
  for (const [isOnIt, isElsewhere] of [[false, false], [true, false], [true, true]] as const) {
    let answer: (all: ModFinding[]) => void = () => {};
    known = new Promise((ready) => (answer = ready));
    await open([finding("missing", "glass-lib", [mod("Lights")])]);
    const button = screen.getByRole("button", { name: "Looking: glass-lib" });
    if (isOnIt) button.focus();
    // The player goes to another window, and the button stays the one that has it.
    if (isElsewhere) fireEvent.blur(button);
    answer([finding("missing", "glass-lib", [mod("Lights")])]);
    await wait();
    const word = screen.getByText("Not found on Modrinth");
    expect(document.activeElement).toBe(isOnIt ? word : document.body);
    cleanup();
  }
});

test("two files of a mod that both have to be there stop the game", async () => {
  await open([finding("twice", "Lights", [mod("Lights", "1.0"), mod("Lights", "2.0")], { isEither: true, stopsTheGame: true })]);
  screen.getByRole("button", { name: "Start anyway" });
  screen.getByText("The game would stop at its start because of its mods.");
});

test("what Modrinth said stays while something else is dealt with", async () => {
  const glass = finding("missing", "Glass", [mod("Lights")], { project: "glass" });
  const none = finding("missing", "none", [mod("Lights")], { needs: ["none"] });
  const files = [finding("missing", "glass-lib", [mod("Lights")]), none];
  const fires = finding("otherGame", "26.4.1", [mod("Fires")]);
  known = [fires, glass, none];
  await open([fires, ...files]);
  screen.getByText("Not found on Modrinth");

  findings = files;
  known = new Promise(() => {});
  await press("Turn off Fires");
  screen.getByText("Glass is missing. It is needed by Lights.");
  screen.getByRole("button", { name: "Install Glass" });
  screen.getByText("Not found on Modrinth");
  expect(screen.queryByRole("button", { name: /Looking/ })).toBeNull();
});

test("a look that does not work ends the question to Modrinth on the screen", async () => {
  known = new Promise(() => {});
  await open([finding("missing", "glass-lib", [mod("Lights")])]);
  screen.getByRole("button", { name: "Looking: glass-lib" });
  findings = { code: "storage", message: "The folder cannot be read." };
  await act(() => window.dispatchEvent(new Event("focus")));
  await wait();
  expect(screen.queryByRole("button", { name: /Looking/ })).toBeNull();
  expect(screen.queryByText("Not found on Modrinth")).toBeNull();
});

test("an answer of Modrinth that comes after a newer look says nothing any more", async () => {
  let answer: (all: ModFinding[]) => void = () => {};
  known = new Promise((ready) => (answer = ready));
  await open([finding("missing", "glass-lib", [mod("Lights")])]);
  findings = [];
  await act(() => window.dispatchEvent(new Event("focus")));
  await wait();

  answer([finding("missing", "Glass", [mod("Lights")], { project: "glass" })]);
  await wait();
  expect(screen.queryByRole("listitem")).toBeNull();
});

test("when the game has ended the mods are looked at again", async () => {
  const twice = [finding("twice", "Lights", [mod("Lights", "1.0"), mod("Lights", "2.0")])];
  findings = twice;
  const shown = (isRunning: boolean) => (
    <ModFindings id="modded" hasStopped={false} isRunning={isRunning} onRemoved={() => {}} onAsking={() => {}}>
      {() => null}
    </ModFindings>
  );
  const { rerender } = render(shown(true));
  await wait();
  screen.getByRole("listitem");

  findings = [];
  rerender(shown(false));
  await wait();
  expect(screen.queryByRole("listitem")).toBeNull();
});

test("another version of a library can be chosen, and why it did not come is said", async () => {
  await open([finding("otherBuild", "Glass", [mod("Lights")], { project: "glass" })]);
  await press("Choose another version of Glass");
  expect(screen.getByRole("dialog", { name: "Choose a version of Glass" })).toBeTruthy();
  await press("Use this version");
  expect(done).toEqual([["choose_version", { instance: "modded", project: "glass", version: "glass2", despite: false }]]);
  expect(screen.queryByRole("dialog")).toBeNull();

  const task = { id: 7, title: "", instance: { id: "modded", work: "update", project: "glass" }, stage: "", percent: null, doneBytes: null, totalBytes: null, ended: 1, ending: 1 } as const;
  const error: CoreError = { code: "network", message: "No answer. Nothing was changed." };
  await act(() => emit("core-event", { type: "task", data: { ...task, percent: 40, ended: null, ending: null, state: { type: "running" } } satisfies Task }));
  // The button that was pressed says how far it is.
  expect(buttons()).toEqual(["Updating 40%: Glass. Open tasks", "Turn off Lights", "Remove Lights"]);
  // And it is as large as before.
  expect(screen.getByText("Updating 40%").parentElement!.dataset.held).toBe("Choose another version of Glass");
  await act(() => emit("core-event", { type: "task", data: { ...task, state: { type: "failed", error } } satisfies Task }));
  expect(buttons()[0]).toBe("Choose another version of Glass");
  await wait();
  screen.getByText("No answer. Nothing was changed.");

  findings = [];
  await act(() => emit("core-event", { type: "task", data: { ...task, state: { type: "finished" } } satisfies Task }));
  await wait();
  screen.getByText("The game can start with your mods now.");
});

test("each mod that needs another version of the same library is said", async () => {
  await open(["Lights", "Lamps"].map((name) => finding("otherBuild", "Glass", [mod(name)], { project: "glass" })));
  expect(screen.getAllByRole("listitem").map((item) => item.querySelector("p")!.textContent)).toEqual([
    "Lights needs another version of Glass.",
    "Lamps needs another version of Glass.",
  ]);
  screen.getByRole("button", { name: "Remove Lights" });
  screen.getByRole("button", { name: "Remove Lamps" });
});
