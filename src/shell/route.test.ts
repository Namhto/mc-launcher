import { expect, test } from "vitest";
import { addressOf, addressOfInstance, INSTANCE, instanceAt, NEW_INSTANCE, screenAt, SCREENS, sidebarOf, SIGN_IN } from "./route";

test("an address leads to its screen, and any other to the instances", () => {
  for (const screen of [...SCREENS, SIGN_IN, NEW_INSTANCE, INSTANCE] as const) expect(screenAt(addressOf(screen))).toBe(screen);

  expect(sidebarOf(NEW_INSTANCE)).toBe("instances");
  expect(sidebarOf(INSTANCE)).toBe("instances");
  expect(sidebarOf("settings")).toBe("settings");
  expect(screenAt("#/presets/42")).toBe("presets");
  for (const other of ["", "#", "#/", "#presets", "#/Presets", "#/presetsx", "#/nothing", "#/constructor"]) {
    expect(screenAt(other)).toBe("instances");
  }
});

test("the address of an instance has the name of its folder, whatever it is", () => {
  for (const id of ["survival", "survival - Copy", "100%", "a#b", "été"]) {
    expect(screenAt(addressOfInstance(id))).toBe(INSTANCE);
    expect(instanceAt(addressOfInstance(id))).toBe(id);
  }
  expect(instanceAt("#/instance")).toBe("");
  expect(instanceAt("#/instance/%")).toBe("");
});
