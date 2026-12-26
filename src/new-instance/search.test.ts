import { expect, test } from "vitest";
import { fits } from "./search";

test("a search finds the versions whose number or word begins with it", () => {
  const ids = ["26.4.1", "26.4.1-rc-4", "25w14craftmine", "1.21.8", "1.18", "1.8.9", "1.14 Pre-Release 5", "b1.8.1"];
  const found = (typed: string) => ids.filter((id) => fits(id, typed));

  expect(found("1.8")).toEqual(["1.8.9", "b1.8.1"]);
  expect(found("21.8")).toEqual(["1.21.8"]);
  expect(found(" PRE-release ")).toEqual(["1.14 Pre-Release 5"]);
  expect(found("craft")).toEqual(["25w14craftmine"]);
  expect(found("rc")).toEqual(["26.4.1-rc-4"]);
  // The first place is in the middle of a number, and a later one is not.
  expect(fits("1.121.21", "21")).toBe(true);
  expect(found("raft")).toEqual([]);
  expect(found(" ")).toEqual(ids);
});
