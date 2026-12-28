import { expect, test } from "vitest";
import { inShort, number } from "./number";

test("a number is written as the mockups write it", () => {
  expect([0, 999, 4420, 14_493].map(number)).toEqual(["0", "999", "4,420", "14,493"]);
  expect([1, 999, 1000, 2_449, 306_900_000].map(inShort)).toEqual(["1", "999", "1K", "2.4K", "307M"]);
});
