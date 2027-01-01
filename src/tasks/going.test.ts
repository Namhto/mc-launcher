import { expect, test } from "vitest";
import type { InstanceWork, Task } from "../core/bindings";
import { goingFor, inShort, whyNotBegun } from "./going";

const task = (work: InstanceWork | null, more: Partial<Task> = {}): Task => ({
  id: 1,
  title: "Survival: starting",
  instance: work && { id: "survival", work },
  state: { type: "running" },
  stage: "",
  percent: null,
  doneBytes: null,
  totalBytes: null,
  ended: null,
  ending: null,
  ...more,
});

test("a button says in short what goes on, and how far it is", () => {
  expect(inShort(task("install"))).toBe("Downloading");
  expect(inShort(task("install", { percent: 62 }))).toBe("Downloading 62%");
  expect(inShort(task("verify", { percent: 5 }))).toBe("Checking 5%");
  expect(inShort(task("mods", { percent: 5 }))).toBe("Adding mods 5%");
  expect(inShort(task("update", { percent: 5 }))).toBe("Updating 5%");
  expect(inShort(task("undo"))).toBe("Going back");
  expect(inShort(task("packs", { percent: 5 }))).toBe("Adding packs 5%");
  expect(inShort(task("updatePacks", { percent: 5 }))).toBe("Updating 5%");
  expect(inShort(task("shaders", { percent: 5 }))).toBe("Adding packs 5%");
  expect(inShort(task("updateShaders", { percent: 5 }))).toBe("Updating 5%");
  expect(inShort(task(null))).toBe("Working");
  expect(inShort(task("launch", { state: { type: "cancelling" } }))).toBe("Cancelling");
});

test("work that did not begin has a reason", () => {
  expect(whyNotBegun({ status: "ok", data: { type: "task", data: 7 } })).toBe("");
  expect(whyNotBegun({ status: "error", error: { code: "signIn", message: "Sign in." } })).toBe("Sign in.");
  const inTheWay = "Something else is going on for this instance. Try again when it is done.";
  expect(whyNotBegun({ status: "ok", data: { type: "inTheWay", data: "delete" } })).toBe(inTheWay);
  const running = "The game of this instance is running. Stop it first, then try again.";
  expect(whyNotBegun({ status: "ok", data: { type: "inTheWay", data: "game" } })).toBe(running);
});

test("a launch counts only what it fetches", () => {
  expect(inShort(task("launch"))).toBe("Starting");
  expect(inShort(task("launch", { percent: 62, totalBytes: 100 }))).toBe("Downloading 62%");
  expect(inShort(task("launch", { percent: 100, totalBytes: 100 }))).toBe("Starting");
  expect(inShort(task("launch", { percent: 7, part: "backUpWorld" }))).toBe("Backing up 7%");
});

test("the work of an instance is the newest that still goes on", () => {
  const tasks = [
    task("install", { id: 1, state: { type: "cancelling" } }),
    task("install", { id: 2 }),
    task("install", { id: 3, state: { type: "finished" } }),
    task("install", { id: 4, instance: { id: "pvp", work: "install" } }),
  ];
  expect(goingFor(tasks, "survival")?.id).toBe(2);
  expect(goingFor(tasks.slice(0, 1), "survival")?.id).toBe(1);
  expect(goingFor(tasks, "creative")).toBeUndefined();
  // Mods go on beside it, and it is what the player waits for.
  for (const work of ["mods", "update", "undo", "packs", "updatePacks", "shaders", "updateShaders"] as const) {
    const mods = task(work, { id: 5 });
    expect(goingFor([...tasks, mods], "survival")?.id).toBe(2);
    expect(goingFor([tasks[2]!, mods], "survival")?.id).toBe(5);
  }
});
