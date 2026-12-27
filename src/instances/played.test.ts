import { expect, test } from "vitest";
import { played } from "./played";

const at = (moment: string) => new Date(moment).getTime() / 1000;

test("the day of the last game is told from today", () => {
  const now = new Date("2026-12-27T00:30:00");
  for (const [moment, words] of [
    ["2026-12-27T00:10:00", "Played today"],
    // The clock was ahead.
    ["2026-12-28T10:00:00", "Played today"],
    // An hour ago, and yesterday all the same.
    ["2026-12-26T23:40:00", "Played yesterday"],
    ["2026-12-25T23:59:00", "Played 2 days ago"],
    ["2026-12-21T08:00:00", "Played 6 days ago"],
    ["2026-12-20T08:00:00", "Played 20 Dec"],
    ["2025-11-12T08:00:00", "Played 12 Nov 2025"],
  ] as const) {
    expect(played(at(moment), now), moment).toBe(words);
  }
});

test("a moment that no date can hold is not told", () => {
  expect(played(1e13)).toBe("Ready to play");
});
