import { expect, test } from "vitest";
import { runTime } from "./useGames";

test("how long a game runs is written in minutes, and in hours from the first one on", () => {
  const after = (seconds: number) => runTime(1000, 1000 + seconds);

  expect([-5, 0, 59.9].map(after)).toEqual([undefined, undefined, undefined]);
  expect([60, 12 * 60 + 59, 3599].map(after)).toEqual(["1 min", "12 min", "59 min"]);
  expect([3600, 26 * 3600 + 300].map(after)).toEqual(["1 h 0 min", "26 h 5 min"]);
});
