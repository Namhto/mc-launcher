import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { makeKept } from "./useKept";

const REFUSED = "refused";
/** What is on the disk, what was saved in which order, and how a save that waits is let go. */
let disk: string;
let begun: string[];
let letGo: (() => void)[];
let useKept: ReturnType<typeof makeKept<string, string, string>>["useKept"];

beforeEach(() => {
  disk = "old";
  begun = [];
  letGo = [];
  ({ useKept } = make());
});

const make = (isOnManyScreens?: boolean) =>
  makeKept<string, string, string>({
    isOnManyScreens,
    read: () => Promise.resolve({ state: disk }),
    save: async (_, change) => {
      begun.push(change);
      await new Promise<void>((done) => letGo.push(done));
      if (change === REFUSED) return "It was refused.";
      disk = change;
      return "";
    },
    changed: (_, change) => change,
  });

afterEach(() => vi.restoreAllMocks());

const wait = () => act(() => new Promise((done) => setTimeout(done)));
const open = async () => {
  const hook = renderHook(() => useKept("one"));
  await wait();
  return hook;
};
/** Lets the save go that has waited longest. */
const save = async () => {
  letGo.shift()!();
  await wait();
};

test("ask waits for the changes before it, and is seen only when it is saved", async () => {
  const { result } = await open();
  let why: string | undefined;
  act(() => {
    result.current.change("first");
    void result.current.ask("asked", () => true).then((answer) => (why = answer));
  });
  await wait();
  expect(begun).toEqual(["first"]);
  expect(result.current.state).toBe("first");

  await save();
  expect(begun).toEqual(["first", "asked"]);
  expect([result.current.state, why]).toEqual(["first", undefined]);
  await save();
  expect([result.current.state, why]).toEqual(["asked", ""]);
});

test("whoever asked says why it was refused, and the screen says it when they are gone", async () => {
  const { result, unmount } = await open();
  let why = "";
  const ask = (isThere: boolean) => act(() => void result.current.ask(REFUSED, () => isThere).then((answer) => (why = answer)));
  ask(true);
  await wait();
  await save();
  expect([why, result.current.refused, result.current.state]).toEqual(["It was refused.", "", "old"]);

  ask(false);
  await wait();
  await save();
  expect(result.current.refused).toBe("It was refused.");

  // The whole screen can be gone. It says it once, when it is opened again.
  ask(false);
  await wait();
  unmount();
  await save();
  const again = await open();
  expect(again.result.current.refused).toBe("It was refused.");
  again.unmount();
  expect((await open()).result.current.refused).toBe("");
});

test("what was refused is over once another part has its change saved", async () => {
  const { result } = await open();
  act(() => result.current.change(REFUSED));
  await wait();
  await save();
  expect(result.current.refused).toBe("It was refused.");
  act(() => void result.current.ask("asked", () => true));
  await wait();
  await save();
  expect([result.current.refused, result.current.state]).toEqual(["", "asked"]);
});

test("with several screens the next one says a refusal that nobody had time to read", async () => {
  ({ useKept } = make(true));
  const now = vi.spyOn(Date, "now").mockReturnValue(100_000);
  const first = await open();
  act(() => first.result.current.change(REFUSED));
  await wait();
  await save();
  expect(first.result.current.refused).toBe("It was refused.");

  now.mockReturnValue(101_000);
  first.unmount();
  const second = await open();
  expect(second.result.current.refused).toBe("It was refused.");
  now.mockReturnValue(104_000);
  second.unmount();
  const third = await open();
  expect(third.result.current.refused).toBe("");

  // Whoever puts it right at once and goes on hears no more of it.
  act(() => third.result.current.change(REFUSED));
  await wait();
  await save();
  act(() => third.result.current.change("right"));
  await wait();
  await save();
  third.unmount();
  const fourth = await open();
  expect(fourth.result.current.refused).toBe("");

  // Also when what puts it right is saved only once the screen is gone.
  act(() => fourth.result.current.change(REFUSED));
  await wait();
  await save();
  act(() => fourth.result.current.change("right again"));
  fourth.unmount();
  await wait();
  await save();
  const fifth = await open();
  expect(fifth.result.current.refused).toBe("");

  // And a screen that opens much later has nothing to do with it.
  act(() => fifth.result.current.change(REFUSED));
  await wait();
  await save();
  fifth.unmount();
  now.mockReturnValue(200_000);
  expect((await open()).result.current.refused).toBe("");
});
