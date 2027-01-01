import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { GameLogLine, Launch, LaunchStep, ModFinding, ModPlan, RunningGame, SignIn, Task } from "../core/bindings";
import { InstanceLogs } from "./InstanceLogs";

const step = (part: LaunchStep["part"], text: string, state: LaunchStep["state"]): LaunchStep => ({ part, text, state });
const steps = [
  step("notRunning", "The game is not running yet", { type: "done" }),
  step("session", "Your session was not renewed.", { type: "noted" }),
  step("files", "Checking the game files", { type: "going" }),
  step("java", "Checking Java", { type: "waiting" }),
];
const wish = { despiteMods: false, withoutOptions: false, withoutBackup: false };
const launch: Launch = { instance: "survival", wish, steps, command: null, hasStarted: false };

const signedIn: SignIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };

/** What the core answers when it is asked for the launch. */
let kept: Launch | null;
let findings: ModFinding[];
/** Whether the instance has mods, what its game has written, and what the core was asked to do. */
let hasMods: boolean;
let log: GameLogLine[];
let checks: number;
/** The log comes after this, and why it cannot be read. */
let logComes: Promise<void> | undefined;
let logProblem: string;
/** What the look at a mod to install comes to. */
let planned: Promise<ModPlan>;
let play: ReturnType<typeof vi.fn<() => Promise<void>>>;

beforeEach(() => {
  kept = launch;
  findings = [];
  hasMods = false;
  log = [];
  checks = 0;
  logComes = undefined;
  logProblem = "";
  play = vi.fn(async () => {});
  mockIPC(
    async (command) => {
      if (command === "launch_of") return kept;
      if (command === "running_games") return [] satisfies RunningGame[];
      if (command === "mod_findings") return findings;
      if (command === "plan_mod") return planned;
      if (command === "mods_there" || command === "tasks") return [];
      if (command === "verify_instance") return { type: "task", data: 40 + ++checks };
      if (command !== "game_log") return null;
      await logComes;
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (logProblem) throw { code: "storage", message: logProblem };
      return { lines: log, first: 0, next: log.length };
    },
    { shouldMockEvents: true },
  );
});

const wait = () => act(() => new Promise((done) => setTimeout(done, 5)));
async function open() {
  const { rerender } = render(<InstanceLogs id="survival" hasMods={hasMods} signIn={signedIn} play={play} onRemoved={() => {}} />);
  await wait();
  return (signIn: SignIn) => rerender(<InstanceLogs id="survival" hasMods={hasMods} signIn={signIn} play={play} onRemoved={() => {}} />);
}
const tell = (told: Launch) => act(() => emit("core-event", { type: "launch", data: told }));
const launchSteps = () => within(screen.getByRole("region", { name: "Launch steps" }));
const lines = () => screen.getAllByRole("listitem").map((line) => line.textContent);
const withStep = (at: number, changed: Partial<LaunchStep>, command: string | null = null): Launch => ({
  ...launch,
  steps: steps.map((one, place) => (place === at ? { ...one, ...changed } : one)),
  command,
});

test("the steps say how each stands, and follow the launch", async () => {
  await open();

  screen.getByRole("heading", { name: "Launch steps" });
  expect(lines()).toEqual([
    "The game is not running yet (done)",
    "Your session was not renewed. (done, with a note)",
    "Checking the game files (in progress)",
    "Checking Java ",
  ]);
  expect(screen.getAllByRole("listitem").findIndex((line) => line.getAttribute("aria-current") === "step")).toBe(2);
  expect(screen.queryByRole("heading", { name: "Launch command" })).toBeNull();

  await tell(withStep(2, { text: "Game files checked", state: { type: "done" } }, "javaw -cp ... Main [removed]"));
  expect(lines()[2]).toBe("Game files checked (done)");
  within(screen.getByRole("region", { name: "Launch command" })).getByText("javaw -cp ... Main [removed]");

  // Another instance is none of this one's business.
  await tell({ ...launch, instance: "pvp", steps: [] });
  expect(lines()).toHaveLength(4);
  await tell(withStep(2, { state: { type: "stopped" } }));
  expect(lines()[2]).toBe("Checking the game files (stopped by you)");
  expect(launchSteps().queryByRole("button")).toBeNull();
});

test("a check that failed says why, and offers what helps", async () => {
  const nowIs = await open();

  await tell(withStep(2, { state: { type: "failed", error: { code: "network", message: "No answer from Mojang." } } }));
  expect(lines()[2]).toMatch(/^Checking the game files \(did not work\)No answer from Mojang\./);
  expect(launchSteps().getByRole("alert").textContent).toBe("No answer from Mojang.");
  expect(screen.queryByRole("link")).toBeNull();
  fireEvent.click(launchSteps().getByRole("button", { name: "Try again" }));
  expect(play).toHaveBeenCalledOnce();
  expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Launch steps" }));

  await tell(withStep(1, { state: { type: "failed", error: { code: "signInOver", message: "Sign in again." } } }));
  nowIs({ type: "signedOut" });
  expect(screen.getByRole("link", { name: "Sign in" }).getAttribute("href")).toBe("#/sign-in/survival/logs");
  expect(launchSteps().queryByRole("button")).toBeNull();
  // Back from the sign-in.
  nowIs(signedIn);
  expect(screen.queryByRole("link")).toBeNull();
  launchSteps().getByRole("button", { name: "Try again" });
});

test("the steps are there for as long as the game starts, and again when it broke", async () => {
  kept = null;
  await open();
  const hasSteps = () => screen.queryByRole("heading", { name: "Launch steps" }) !== null;
  expect(hasSteps()).toBe(false);
  await tell(launch);
  expect(lines()).toHaveLength(4);
  const search = screen.getByRole<HTMLInputElement>("searchbox", { name: "Search the log" });
  fireEvent.change(search, { target: { value: "sodium" } });
  screen.getByRole("heading", { name: "Launch steps" }).focus();

  const game = (state: LaunchStep["state"]): Launch => ({ ...launch, steps: [...steps.slice(0, 2), step("game", "The game", state)], command: "javaw Main", hasStarted: true });
  await tell(game({ type: "going" }));
  expect(hasSteps()).toBe(false);
  screen.getByRole("region", { name: "Launch command" });
  // What a step had to say is still there, and the log is the same one.
  screen.getByText("Your session was not renewed.");
  expect(screen.getByRole("searchbox", { name: "Search the log" })).toBe(search);
  expect(search.value).toBe("sodium");
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Game log" }));

  for (const state of [{ type: "done" }, { type: "stopped" }] as const) {
    await tell(game(state));
    expect(hasSteps()).toBe(false);
  }
  await tell(game({ type: "failed", error: { code: "gameFailed", message: "The game ended with an error." } }));
  launchSteps().getByText("The game ended with an error.");
  // The player looks at the log, and the next start leaves the keyboard there.
  search.focus();
  await tell(launch);
  await tell(game({ type: "going" }));
  expect(document.activeElement).toBe(search);
});

test("what the core told meanwhile is newer than its answer", async () => {
  let answer = () => {};
  mockIPC(
    (command) => {
      if (command === "launch_of") return new Promise((done) => (answer = () => done(null)));
      return command === "running_games" ? [] : { lines: [], first: 0, next: 0 };
    },
    { shouldMockEvents: true },
  );
  await open();

  await tell(launch);
  answer();
  await wait();

  expect(lines()).toHaveLength(4);
});

test("the game starts without a backup that could not be made, when the player wants it", async () => {
  await open();
  const why = "Oakridge: The game has this world open. Close the game first, then try again.";
  const worlds = step("worlds", "Backing up worlds", { type: "failed", error: { code: "gameRunning", message: why } });
  await tell({ ...launch, wish: { ...wish, despiteMods: true }, steps: [...steps.slice(0, 2), worlds] });
  expect(launchSteps().getByRole("alert").textContent).toBe(why);

  fireEvent.click(launchSteps().getByRole("button", { name: "Try again" }));
  expect(play).toHaveBeenLastCalledWith({ ...wish, despiteMods: true });
  fireEvent.click(launchSteps().getByRole("button", { name: "Start without a backup" }));
  expect(play).toHaveBeenLastCalledWith({ despiteMods: true, withoutOptions: false, withoutBackup: true });

  // That held for one start, and the game has started since.
  const ended = step("game", "The game", { type: "failed", error: { code: "gameFailed", message: "The game ended." } });
  await tell({ ...launch, hasStarted: true, wish: { ...wish, despiteMods: true, withoutBackup: true }, steps: [...steps.slice(0, 2), ended] });
  fireEvent.click(launchSteps().getByRole("button", { name: "Try again" }));
  expect(play).toHaveBeenLastCalledWith({ ...wish, despiteMods: true });

  // Any other step that failed offers no such thing.
  await tell({ ...launch, steps: [step("files", "Checking the game files", { type: "failed", error: { code: "network", message: "No answer." } })] });
  expect(screen.queryByRole("button", { name: "Start without a backup" })).toBeNull();
});

test("options that Java does not take can be left out once, and what the player said about the mods stays", async () => {
  const nowIs = await open();
  const message = "Java 25 does not know -XX:+Nonsense.";
  const java = step("java", "Checking Java", { type: "failed", error: { code: "javaOptionsRefused", message } });

  await tell({ ...launch, wish: { ...wish, despiteMods: true }, steps: [...steps.slice(0, 3), java] });
  expect(launchSteps().getByRole("alert").textContent).toBe(message);
  expect(launchSteps().getByRole("link", { name: "Java options" }).getAttribute("href")).toBe("#/instance/survival/java");
  fireEvent.click(launchSteps().getByRole("button", { name: "Start once without the extra options" }));
  expect(play).toHaveBeenLastCalledWith({ despiteMods: true, withoutOptions: true, withoutBackup: false });

  // Something else goes wrong on that way.
  const files = step("files", "Checking the game files", { type: "failed", error: { code: "network", message: "No network." } });
  await tell({ ...launch, wish: { ...wish, withoutOptions: true }, steps: [...steps.slice(0, 2), files] });
  fireEvent.click(launchSteps().getByRole("button", { name: "Try again" }));
  expect(play).toHaveBeenLastCalledWith({ despiteMods: false, withoutOptions: true, withoutBackup: false });

  nowIs({ type: "signedOut" });
  launchSteps().getByRole("link", { name: "Sign in" });
  expect(launchSteps().queryByRole("button")).toBeNull();
});

const line: GameLogLine = { number: 0, at: null, clock: "12:01:07", thread: "main", level: "info", text: "Setting user" };
const gameLog = () => screen.queryByRole("region", { name: "Game log" });

test("no empty log stands beside the mods that stop the game", async () => {
  const mods = step("mods", "Checking your mods", { type: "failed", error: { code: "modsDoNotFit", message: "In the tray." } });
  kept = { ...launch, steps: [mods] };
  await open();
  launchSteps();
  expect(gameLog()).toBeNull();

  // The log of the game before has something to say.
  log = [line];
  await act(() => emit("core-event", { type: "gameLog", data: "survival" }));
  await wait();
  expect(gameLog()).not.toBeNull();

  // Beside any other step an empty one stays, because the next lines come there.
  cleanup();
  log = [];
  kept = launch;
  await open();
  expect(gameLog()).not.toBeNull();
});

test("a log that nobody has read or that cannot be read is not taken for an empty one", async () => {
  kept = { ...launch, steps: [step("mods", "Checking your mods", { type: "failed", error: { code: "modsDoNotFit", message: "In the tray." } })] };
  let answer = () => {};
  logComes = new Promise((done) => (answer = done));
  await open();
  expect(gameLog()).not.toBeNull();
  await act(async () => {
    answer();
    await new Promise((done) => setTimeout(done, 5));
  });
  expect(gameLog()).toBeNull();

  logProblem = "The log cannot be read.";
  await act(() => emit("core-event", { type: "gameLog", data: "survival" }));
  await wait();
  screen.getByText("The log cannot be read.");
});

test("after a crash the game files can be checked, and an instance with mods leads to them", async () => {
  kept = { ...launch, steps: [step("game", "The game", { type: "failed", error: { code: "gameFailed", message: "The game ended with an error." } })], hasStarted: true };
  await open();
  expect(launchSteps().queryByRole("link", { name: "Go to the mods" })).toBeNull();
  cleanup();
  hasMods = true;
  await open();
  expect(launchSteps().getByRole("link", { name: "Go to the mods" }).getAttribute("href")).toBe("#/instance/survival/mods");

  fireEvent.click(launchSteps().getByRole("button", { name: "Check game files" }));
  await wait();
  expect(checks).toBe(1);
  const check: Task = { id: 41, title: "Survival: checking the game files", instance: { id: "survival", work: "verify", project: null }, state: { type: "running" }, stage: "", percent: 30, doneBytes: null, totalBytes: null, ended: null, ending: null, made: null };
  await act(() => emit("core-event", { type: "task", data: check }));
  launchSteps().getByRole("button", { name: "Checking 30%" });
  await act(() => emit("core-event", { type: "task", data: { ...check, state: { type: "finished" }, stage: "Every file is as it should be", ended: 1, ending: 1 } }));
  expect(launchSteps().getByRole("status").textContent).toBe("Every file is as it should be");
  launchSteps().getByRole("button", { name: "Check game files" });
});

test("mods that stop the game are named with what helps, and who is signed out signs in", async () => {
  const nowIs = await open();
  findings = [{ problem: "otherGame", stopsTheGame: true, other: "26.4.1", needs: [], mods: [{ file: "a.jar", name: "Lights", version: "1" }], isEither: false, off: null, project: null }];
  const mods = step("mods", "Checking your mods", { type: "failed", error: { code: "modsDoNotFit", message: "In the tray." } });

  await tell({ ...launch, steps: [...steps.slice(0, 2), mods] });
  await wait();
  launchSteps().getByText("Lights is not made for Minecraft 26.4.1.");
  expect(screen.queryByText("In the tray.")).toBeNull();
  fireEvent.click(launchSteps().getByRole("button", { name: "Start anyway" }));
  expect(play).toHaveBeenLastCalledWith({ despiteMods: true, withoutOptions: false, withoutBackup: false });
  fireEvent.click(launchSteps().getByRole("button", { name: "Try again" }));
  expect(play).toHaveBeenLastCalledWith(wish);

  nowIs({ type: "signedOut" });
  launchSteps().getByRole("link", { name: "Sign in" });
  expect(launchSteps().queryByRole("button", { name: /Try again|Start anyway/ })).toBeNull();

  // A note has nothing to try again. Once the game runs, it is one line that opens.
  nowIs(signedIn);
  const noted = { ...launch, steps: [...steps.slice(0, 2), step("mods", "Some mods do not fit", { type: "noted" })] };
  await tell(noted);
  launchSteps().getByRole("button", { name: "Turn off Lights" });
  expect(launchSteps().queryByRole("button", { name: "Try again" })).toBeNull();
  await tell({ ...noted, hasStarted: true });
  await wait();
  const note = screen.getByText("Some mods do not fit").closest("details")!;
  expect(note.open).toBe(false);
  within(note).getByText("Turn off Lights");
});

/** A launch whose mods have a note, with one that can be removed. */
const withNote = () => {
  const mod = { name: "Lights", file: "lights.jar", version: "1" };
  findings = [{ problem: "otherGame", isEither: false, mods: [mod], other: "Minecraft 26.4.1", needs: [], off: null, project: null, stopsTheGame: false }];
  return { ...launch, steps: [...steps.slice(0, 2), step("mods", "Some mods do not fit", { type: "noted" })] };
};
const cancel = () => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
const withFocus = (element: HTMLElement) => act(() => element.focus());

test("a question about a mod stays open while the game starts, and then the steps go", async () => {
  const noted = withNote();
  kept = noted;
  await open();
  const remove = launchSteps().getByRole("button", { name: "Remove Lights" });
  withFocus(remove);
  fireEvent.click(remove);
  await tell({ ...noted, hasStarted: true });
  screen.getByRole("dialog");
  launchSteps();
  cancel();
  await wait();
  expect(screen.queryByRole("region", { name: "Launch steps" })).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Game log" }));
});

test("a question about a mod stays open when the game breaks, and then the steps have the keyboard", async () => {
  const running = { ...withNote(), hasStarted: true };
  kept = running;
  await open();
  const broken = { ...running, steps: [...running.steps, step("game", "The game", { type: "failed", error: { code: "gameFailed", message: "It broke." } })] };
  const note = screen.getByText("Some mods do not fit").closest("details")!;
  note.open = true;
  const remove = within(note).getByText("Remove Lights");
  withFocus(remove);
  fireEvent.click(remove);
  await tell(broken);
  screen.getByRole("dialog");
  expect(screen.queryByRole("region", { name: "Launch steps" })).toBeNull();
  cancel();
  await wait();
  expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Launch steps" }));
});

test("the keyboard goes from the notes to the steps when the game breaks", async () => {
  const running = { ...withNote(), hasStarted: true };
  kept = running;
  await open();
  withFocus(screen.getByText("Some mods do not fit").closest("summary")!);
  await tell({ ...running, steps: [...running.steps, step("game", "The game", { type: "failed", error: { code: "gameFailed", message: "It broke." } })] });
  expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Launch steps" }));
});

test.each(["is open", "is being looked for"])("a question about installing a mod that %s stays when the game breaks", async (state) => {
  const running = { ...withNote(), hasStarted: true };
  kept = running;
  findings = [{ ...findings[0]!, problem: "missing", other: "Glass", project: "glass" }];
  const plan: ModPlan = { name: "Glass", brings: [], turnsOn: [], replaces: [], problems: [{ type: "gone", data: { project: null, neededBy: { project: "glass", name: "Glass" } } }], isThere: false };
  let answer = () => {};
  planned = new Promise((done) => (answer = () => done(plan)));
  await open();
  screen.getByText("Some mods do not fit").closest("details")!.open = true;
  fireEvent.click(await screen.findByRole("button", { name: "Install Glass" }));
  const isOpen = state === "is open";
  if (isOpen) answer();
  await wait();

  await tell({ ...running, steps: [...running.steps, step("game", "The game", { type: "failed", error: { code: "gameFailed", message: "It broke." } })] });
  expect(screen.queryByRole("region", { name: "Launch steps" })).toBeNull();
  answer();
  await wait();
  cancel();
  await wait();
  launchSteps();
});

test("too much memory leads to its slider", async () => {
  await open();
  const java = step("java", "Checking Java", { type: "failed", error: { code: "javaHasNoMemory", message: "Move the slider down." } });

  await tell({ ...launch, steps: [...steps.slice(0, 3), java] });
  expect(launchSteps().getByRole("link", { name: "Go to the slider" }).getAttribute("href")).toBe("#/instance/survival/settings");
  launchSteps().getByRole("button", { name: "Try again" });
});
