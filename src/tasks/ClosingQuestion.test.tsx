import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CoreEvent, Task } from "../core/bindings";
import { ClosingQuestion } from "./ClosingQuestion";

const task = (id: number, title: string, type: "running" | "finished"): Task => ({
  id,
  title,
  instance: null,
  state: { type },
  stage: "",
  percent: null,
  doneBytes: null,
  totalBytes: null,
  ended: null,
  ending: null,
});

let asked: string[];
const settle = () => act(() => new Promise((done) => setTimeout(done, 5)));
const send = (event: CoreEvent) => act(() => emit("core-event", event));
const question = () => screen.queryByRole("dialog", { name: "Close MC Launcher?" });
/** How many tasks still run, and what happens to them. */
const says = () => screen.getAllByRole("status").map((line) => line.textContent).join(" ").trim();
const lists = () => screen.queryAllByRole("listitem").map((item) => item.textContent);

beforeEach(async () => {
  asked = [];
  mockIPC(
    (command) => {
      if (command === "tasks") {
        return [task(1, "Survival: getting the game", "running"), task(2, "PvP: getting the game", "running"), task(3, "Old", "finished")];
      }
      asked.push(command);
      return null;
    },
    { shouldMockEvents: true },
  );
  render(<ClosingQuestion />);
  await settle();
});

test("nothing is asked until the player wants to close the launcher, and staying leaves the tasks alone", async () => {
  expect(question()).toBeNull();

  await send({ type: "closeAsked" });
  expect(question()).not.toBeNull();
  // From its first moment on.
  expect(says()).toBe("2 tasks are still running. Closing stops them, and no half file is left behind.");
  expect(lists()).toEqual(["Survival: getting the game", "PvP: getting the game"]);
  fireEvent.click(screen.getByRole("button", { name: "Keep it open" }));

  expect(question()).toBeNull();
  expect(asked).toEqual([]);
  // The next time it is asked again.
  await send({ type: "closeAsked" });
  expect(question()).not.toBeNull();
});

test("closing ends the tasks, and the question says so", async () => {
  await send({ type: "closeAsked" });
  await settle();
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    await Promise.resolve();
  });

  expect(asked).toEqual(["close_launcher"]);
  expect(says()).toMatch(/Stopping what runs\. This takes a moment\.$/);
  // They are stopped by now, so there is no way back.
  fireEvent.click(screen.getByRole("button", { name: "Keep it open" }));
  expect(question()).not.toBeNull();
});

test("the question follows the tasks that end meanwhile", async () => {
  await send({ type: "closeAsked" });
  await settle();
  await send({ type: "task", data: task(1, "Survival: getting the game", "finished") });
  expect(says()).toMatch(/^1 task is still running\./);
  await send({ type: "task", data: task(2, "PvP: getting the game", "finished") });
  expect(says()).toBe("Nothing is running any more.");
  expect(lists()).toEqual([]);
});
