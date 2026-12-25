import { expect, test } from "vitest";
import { addressOf, screenAt, SCREENS, SIGN_IN } from "./route";

test("an address leads to its screen, and any other to the instances", () => {
  for (const screen of [...SCREENS, SIGN_IN] as const) expect(screenAt(addressOf(screen))).toBe(screen);

  expect(screenAt("#/presets/42")).toBe("presets");
  for (const other of ["", "#", "#/", "#presets", "#/Presets", "#/presetsx", "#/nothing", "#/constructor"]) {
    expect(screenAt(other)).toBe("instances");
  }
});
