import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Launch, LaunchStep, ModFinding, RunningGame, SignIn } from "../core/bindings";
import { InstanceLogs } from "./InstanceLogs";

const step = (part: LaunchStep["part"], text: string, state: LaunchStep["state"]): LaunchStep => ({ part, text, state });
const steps = [
  step("notRunning", "The game is not running yet", { type: "done" }),
  step("session", "Your session was not renewed.", { type: "noted" }),
  step("files", "Checking the game files", { type: "going" }),
  step("java", "Checking Java", { type: "waiting" }),
];
const launch: Launch = { instance: "survival", steps, command: null };

const signedIn: SignIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };

/** What the core answers when it is asked for the launch. */
let kept: Launch | null;
let running: RunningGame[];
let findings: ModFinding[];
let play: ReturnType<typeof vi.fn<() => Promise<void>>>;

beforeEach(() => {
  kept = launch;
  running = [];
  findings = [];
  play = vi.fn(async () => {});
  mockIPC(
    (command) => {
      if (command === "launch_of") return kept;
      if (command === "running_games") return running;
      if (command === "mod_findings") return findings;
      if (command === "mods_there" || command === "tasks") return [];
      return command === "game_log" ? { lines: [], first: 0, next: 0 } : null;
    },
    { shouldMockEvents: true },
  );
});

const wait = () => act(() => new Promise((done) => setTimeout(done, 5)));
async function open() {
  const { rerender } = render(<InstanceLogs id="survival" signIn={signedIn} play={play} onRemoved={() => {}} />);
  await wait();
  return (signIn: SignIn) => rerender(<InstanceLogs id="survival" signIn={signIn} play={play} onRemoved={() => {}} />);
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
  expect(screen.getByRole("link", { name: "Sign in" }).getAttribute("href")).toBe("#/sign-in");
  expect(launchSteps().queryByRole("button")).toBeNull();
  // Back from the sign-in.
  nowIs(signedIn);
  expect(screen.queryByRole("link")).toBeNull();
  launchSteps().getByRole("button", { name: "Try again" });
});

test("without a launch the screen says when there is one", async () => {
  kept = null;
  await open();

  screen.getByText("The steps of a launch appear here when you press Play.");
  await tell(launch);
  expect(lines()).toHaveLength(4);
});

test("of a game that an earlier launcher started there are no steps", async () => {
  kept = null;
  running = [{ instance: "survival", name: "Survival", since: 0, stopping: false }];
  await open();

  screen.getByText("This game was started before MC Launcher was opened, so its steps are not here.");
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

test("mods that stop the game are named with what helps, and who is signed out signs in", async () => {
  const nowIs = await open();
  findings = [{ problem: "otherGame", stopsTheGame: true, other: "26.4.1", needs: "", mods: [{ file: "a.jar", name: "Lights", version: "1" }], isEither: false, off: null, project: null }];
  const mods = step("mods", "Checking your mods", { type: "failed", error: { code: "modsDoNotFit", message: "In the tray." } });

  await tell({ ...launch, steps: [...steps.slice(0, 2), mods] });
  await wait();
  launchSteps().getByText("Lights is not made for Minecraft 26.4.1.");
  expect(screen.queryByText("In the tray.")).toBeNull();
  fireEvent.click(launchSteps().getByRole("button", { name: "Start anyway" }));
  expect(play).toHaveBeenLastCalledWith(true);
  fireEvent.click(launchSteps().getByRole("button", { name: "Try again" }));
  expect(play).toHaveBeenLastCalledWith(false);

  nowIs({ type: "signedOut" });
  launchSteps().getByRole("link", { name: "Sign in" });
  expect(launchSteps().queryByRole("button", { name: /Try again|Start anyway/ })).toBeNull();

  // A note has nothing to try again.
  nowIs(signedIn);
  await tell({ ...launch, steps: [...steps.slice(0, 2), step("mods", "Some mods do not fit", { type: "noted" })] });
  launchSteps().getByRole("button", { name: "Turn off Lights" });
  expect(launchSteps().queryByRole("button", { name: "Try again" })).toBeNull();
});
