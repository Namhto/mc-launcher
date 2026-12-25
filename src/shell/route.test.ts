import { expect, test } from "vitest";
import { addressOf, screenAt, SCREENS } from "./route";

test("an address leads to its screen, and any other to the instances", () => {
  for (const screen of SCREENS) expect(screenAt(addressOf(screen))).toBe(screen);

  expect(screenAt("#/presets/42")).toBe("presets");
  for (const other of ["", "#", "#/", "#presets", "#/Presets", "#/presetsx", "#/nothing", "#/constructor"]) {
    expect(screenAt(other)).toBe("instances");
  }
});
