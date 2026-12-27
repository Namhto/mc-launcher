import { expect, test } from "vitest";
import type { Task } from "../core/bindings";
import { goingFor } from "./going";

test("the work of an instance is the newest that still goes on", () => {
  const task = (id: number, instance: string, type: "running" | "cancelling" | "finished"): Task => ({
    id,
    title: "",
    instance: { id: instance, work: "install" },
    state: { type },
    stage: "",
    percent: null,
    doneBytes: null,
    totalBytes: null,
    ended: null,
    ending: null,
  });
  const tasks = [task(1, "survival", "cancelling"), task(2, "survival", "running"), task(3, "survival", "finished"), task(4, "pvp", "running")];

  expect(goingFor(tasks, "survival")?.id).toBe(2);
  expect(goingFor(tasks.slice(0, 1), "survival")?.id).toBe(1);
  expect(goingFor(tasks, "creative")).toBeUndefined();
});
