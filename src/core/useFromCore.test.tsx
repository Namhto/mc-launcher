import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, render, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { useFromCore } from "./useFromCore";

/** The answers that the core still owes, by what was asked for. */
let owed: Record<string, (answer: string | null) => void>;
beforeEach(() => {
  owed = {};
  mockIPC(() => null, { shouldMockEvents: true });
});

const soon = () => act(() => new Promise((done) => setTimeout(done, 5)));
const tell = (data: string) => act(() => emit("core-event", { type: "gameLog", data }));
const answer = (give: () => void) => act(() => Promise.resolve().then(give));
const shown = () => screen.getByRole("paragraph").textContent;

function Shown({ of }: { of: string }) {
  const now = useFromCore("gameLog", {
    ask: () => new Promise<string | null>((done) => (owed[of] = done)),
    isMine: (told) => told.startsWith(of),
    of,
  });
  return <p>{now === undefined ? "nothing yet" : (now ?? "none")}</p>;
}

test("the answer of the core is there until an event says something newer", async () => {
  render(<Shown of="one" />);
  expect(shown()).toBe("nothing yet");
  await soon();
  await answer(() => owed.one!(null));
  expect(shown()).toBe("none");

  await tell("two: not about this one");
  expect(shown()).toBe("none");
  await tell("one: newer");
  expect(shown()).toBe("one: newer");
});

test("an answer that comes after an event does not take it back", async () => {
  render(<Shown of="one" />);
  await soon();

  await tell("one: newer");
  await answer(() => owed.one!("one: older"));

  expect(shown()).toBe("one: newer");
});

test("for another thing the core is asked anew, and the answer about the one before does not count", async () => {
  const { rerender } = render(<Shown of="one" />);
  await soon();
  await tell("one: newer");
  rerender(<Shown of="two" />);
  await soon();

  await answer(() => owed.two!("two: answered"));
  await answer(() => owed.one!("one: late"));
  expect(shown()).toBe("two: answered");
  await tell("one: more");
  expect(shown()).toBe("two: answered");
});
