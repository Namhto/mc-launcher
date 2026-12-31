import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { GameLogLine, LogLevel } from "../core/bindings";
import { GameLog, headOf } from "./GameLog";
import { useGameLog } from "./useGameLog";

/** What the core has, and what it was asked for. */
let kept: GameLogLine[];
let first: number;
let asked: [string, unknown][];
let refusal: string;
/** While it is there, the core answers only once it is done. */
let held: Promise<void> | undefined;

const line = (number: number, text: string, level: LogLevel = "info", more: Partial<GameLogLine> = {}): GameLogLine => ({
  number,
  at: null,
  clock: "12:01:07",
  thread: "main",
  level,
  text,
  ...more,
});

beforeEach(() => {
  kept = [line(0, "Setting user: Steve"), line(1, "An old pack", "warning"), line(2, "It broke\n\tat a.B", "error")];
  first = 0;
  asked = [];
  refusal = "";
  held = undefined;
  mockIPC(async (command, args) => {
    asked.push([command, args]);
    // eslint-disable-next-line @typescript-eslint/only-throw-error
    if (refusal) throw { code: "unavailable", message: refusal };
    if (command !== "game_log") return null;
    const { after } = args as { after: number };
    const answer = { lines: kept.filter(({ number }) => number >= Math.max(after, first)), first, next: (kept.at(-1)?.number ?? -1) + 1 };
    await held;
    return answer;
  }, { shouldMockEvents: true });
});

const wait = () => act(() => new Promise((done) => setTimeout(done, 5)));
/** As the screen of an instance has it. */
const Shown = () => <GameLog id="survival" log={useGameLog("survival")} />;
async function open() {
  render(<Shown />);
  await wait();
}
const lines = () => [...document.querySelectorAll(".game-log-line")].map((each) => each.textContent);
const button = (name: string) => screen.getByRole("button", { name });
async function tellOfMore(instance = "survival") {
  await act(() => emit("core-event", { type: "gameLog", data: instance }));
  await wait();
}

test("the log follows the game, and asks only for what is new", async () => {
  await open();
  expect(lines()).toEqual([
    "12:01:07 main/INFO Setting user: Steve",
    "12:01:07 main/WARN An old pack",
    "12:01:07 main/ERROR It broke\n\tat a.B",
  ]);

  kept.push(line(3, "more"));
  await tellOfMore("pvp");
  expect(lines()).toHaveLength(3);
  await tellOfMore();
  expect(lines()).toHaveLength(4);
  expect(asked).toEqual([
    ["game_log", { instance: "survival", after: 0 }],
    ["game_log", { instance: "survival", after: 3 }],
  ]);

  // The core keeps so many lines. The next game begins with none of them.
  first = 2;
  kept.push(line(4, "and more"));
  await tellOfMore();
  expect(lines().map((text) => text.slice(-8))).toEqual(["\n\tat a.B".slice(-8), "NFO more", "and more"]);
  first = 5;
  await tellOfMore();
  expect(lines()).toEqual([]);
  screen.getByText("What the game writes appears here once it starts.");
  expect(screen.queryByRole("button", { name: "Show all lines" })).toBeNull();
});

test("lines that come while the core is being asked are not lost", async () => {
  let answer = () => {};
  held = new Promise((done) => (answer = done));
  await open();
  kept.push(line(3, "the last one"));
  await tellOfMore();
  expect(lines()).toEqual([]);

  held = undefined;
  answer();
  await wait();

  expect(lines()).toHaveLength(4);
  expect(lines().at(-1)).toBe("12:01:07 main/INFO the last one");
});

test("a line says when it was written, where and how bad it is, as far as that is known", () => {
  const noon = new Date(2026, 11, 27, 12, 1, 7).getTime() / 1000;

  expect(headOf(line(0, "", "info", { at: noon, clock: null }))).toBe("12:01:07 main/INFO");
  expect(headOf(line(0, "", "error", { thread: null }))).toBe("12:01:07 ERROR");
  const ofJava = { clock: null, thread: null };
  expect(headOf(line(0, "Picked up something", "info", ofJava))).toBe("");
  expect(headOf(line(0, "Picked up something", "warning", ofJava))).toBe("WARN");
  expect(headOf(line(0, "It broke", "error", ofJava))).toBe("ERROR");
  expect(headOf(line(0, "\tat a.B", "error", ofJava))).toBe("");
});

test("the levels and the search choose the lines, and Copy takes those", async () => {
  const copied: string[] = [];
  vi.stubGlobal("navigator", { clipboard: { writeText: (text: string) => Promise.resolve(void copied.push(text)) } });
  await open();
  const count = () => lines().length;

  expect(screen.getByRole("group", { name: "Show" }).textContent).toBe("InfoWarnings 1Errors 1");
  fireEvent.click(button("Info"));
  expect(button("Info").getAttribute("aria-pressed")).toBe("false");
  expect(count()).toBe(2);
  fireEvent.click(button("Warnings 1"));
  expect(lines()).toEqual(["12:01:07 main/ERROR It broke\n\tat a.B"]);
  fireEvent.click(button("Copy"));
  await screen.findByText("Copied. You can paste it now.");
  expect(copied).toEqual(["12:01:07 main/ERROR It broke\n\tat a.B"]);

  fireEvent.click(button("Info"));
  fireEvent.click(button("Warnings 1"));
  const search = screen.getByRole("searchbox", { name: "Search the log" });
  fireEvent.change(search, { target: { value: " OLD " } });
  expect(lines()).toEqual(["12:01:07 main/WARN An old pack"]);
  // What stands before the text is searched too.
  fireEvent.change(search, { target: { value: "main/err" } });
  expect(count()).toBe(1);
  fireEvent.change(search, { target: { value: "nothing" } });
  screen.getByText("No line fits what you are looking for.");
  fireEvent.click(button("Copy"));
  expect(copied).toHaveLength(1);
  fireEvent.click(button("Info"));

  // One button brings all of them back.
  fireEvent.click(button("Show all lines"));
  expect(count()).toBe(3);
  expect(button("Info").getAttribute("aria-pressed")).toBe("true");
  expect(document.activeElement).toBe(search);
  expect(screen.queryByRole("button", { name: "Show all lines" })).toBeNull();
  vi.unstubAllGlobals();
});

test("the folder is opened, and a refusal is said", async () => {
  await open();

  fireEvent.click(button("Open log folder"));
  await wait();
  expect(asked.at(-1)).toEqual(["show_log_folder", { instance: "survival" }]);
  expect(screen.getByRole("alert").textContent).toBe("");
  refusal = "The folder could not be opened. Try again.";
  fireEvent.click(button("Open log folder"));
  await wait();
  expect(screen.getByRole("alert").textContent).toBe(refusal);
});

test("the end stays in view until the player scrolls away from it", async () => {
  let resize = () => {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(onChange: () => void) {
        resize = onChange;
      }
      observe = () => undefined;
      disconnect = () => undefined;
    },
  );
  await open();
  const pane = document.querySelector<HTMLElement>(".game-log-lines")!;
  let height = 1000;
  let room = 300;
  Object.defineProperties(pane, { scrollHeight: { get: () => height }, clientHeight: { get: () => room } });
  const more = async () => {
    height += 100;
    kept.push(line(kept.length, "more"));
    await tellOfMore();
  };

  await more();
  expect(pane.scrollTop).toBe(1100);
  resize();
  // Less room, and no new line. The browser may tell of a scroll before it tells of the size.
  room = 200;
  pane.scrollTop = 800;
  fireEvent.scroll(pane);
  resize();
  expect(pane.scrollTop).toBe(1100);
  pane.scrollTop = 400;
  fireEvent.scroll(pane);
  await more();
  resize();
  expect(pane.scrollTop).toBe(400);
  pane.scrollTop = 1000;
  fireEvent.scroll(pane);
  await more();
  expect(pane.scrollTop).toBe(1300);

  // The browser can tell of a size once more when the player has just left the screen.
  cleanup();
  expect(resize).not.toThrow();
});
