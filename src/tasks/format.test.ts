import { expect, test } from "vitest";
import type { Task } from "../core/bindings";
import { clock, timeOfDay, count, progress, size, sizes } from "./format";

const MB = 1024 * 1024;

test("a size is written in the largest unit it fills, cut off and never rounded up", () => {
  expect(size(0)).toBe("0 KB");
  expect(size(512)).toBe("0.5 KB");
  expect(size(1024 * 1024 - 1)).toBe("1023 KB");
  expect(size(1.5 * MB)).toBe("1.5 MB");
  expect(size(9.99 * MB)).toBe("9.9 MB");
  expect(size(239.9 * MB)).toBe("239 MB");
  expect(size(1.4 * 1024 * MB)).toBe("1.4 GB");
});

test("a part and its whole are written in the unit of the whole", () => {
  expect(sizes(148 * MB, 239 * MB)).toBe("148 of 239 MB");
  expect(sizes(2.1 * MB, 4.4 * MB)).toBe("2.1 of 4.4 MB");
  expect(sizes(300 * 1024, 4.4 * MB)).toBe("0.2 of 4.4 MB");
  expect(sizes(0, 4.4 * MB)).toBe("0 of 4.4 MB");
  // A file that grew while it was fetched never shows more than the whole.
  expect(sizes(5 * MB, 4.4 * MB)).toBe("4.4 of 4.4 MB");
});

test("the progress of a task says as much as is known", () => {
  const task: Task = {
    id: 1,
    title: "A task",
    state: { type: "running" },
    stage: "",
  };

  expect(progress(task)).toBe("");
  expect(progress({ ...task, percent: 62 })).toBe("62%");
  expect(
    progress({
      ...task,
      percent: 62,
      doneBytes: 148 * MB,
      totalBytes: 239 * MB,
    }),
  ).toBe("62% · 148 of 239 MB");
  expect(progress({ ...task, percent: null, doneBytes: 3 * MB, totalBytes: null })).toBe("3.0 MB");
  expect(progress({ ...task, percent: 0, doneBytes: 0, totalBytes: 0 })).toBe("0%");
});

test("a moment is written as the time of day, the way each language writes it", () => {
  const afternoon = 1_798_208_400;
  const morning = afternoon - 5 * 3600 + 5 * 60;
  // The space before "PM" is a narrow one that does not break.
  const at = (language: string, seconds: number) =>
    clock(seconds, timeOfDay(language, "UTC")).replace(/\s/g, " ");

  expect([at("en-GB", afternoon), at("en-GB", morning)]).toEqual(["14:20", "09:25"]);
  expect([at("fr-FR", afternoon), at("fr-FR", morning)]).toEqual(["14:20", "09:25"]);
  expect([at("de-DE", afternoon), at("de-DE", morning)]).toEqual(["14:20", "09:25"]);
  expect([at("en-US", afternoon), at("en-US", morning)]).toEqual(["2:20 PM", "9:25 AM"]);
  // Without a format it is the one of this computer, whatever that is.
  expect(clock(afternoon)).toBe(timeOfDay().format(new Date(afternoon * 1000)));
});

test("tasks are counted in words", () => {
  expect(count(1)).toBe("1 task");
  expect(count(2)).toBe("2 tasks");
});
