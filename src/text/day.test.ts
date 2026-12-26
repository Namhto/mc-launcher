import { expect, test } from "vitest";
import { day, dayFormat } from "./day";

test("a day has the month as a word, so that nobody takes it for the day", () => {
  expect(day(1_797_518_200, dayFormat("UTC"))).toBe("17 Dec 2026");
  // Late in the evening there, the next morning here.
  expect(day(1_797_548_400, dayFormat("America/New_York"))).toBe("17 Dec 2026");
  expect(day(1_797_548_400, dayFormat("Asia/Tokyo"))).toBe("18 Dec 2026");
});
