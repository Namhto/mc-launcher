import { expect, test } from "vitest";
import { ADD_MODS, addressOf, addressOfInstance, INSTANCE, instanceAt, MODDED, NEW_INSTANCE, partAt, screenAt, SCREENS, sidebarOf, SIGN_IN } from "./route";

test("an address leads to its screen, and any other to the instances", () => {
  for (const screen of [...SCREENS, SIGN_IN, NEW_INSTANCE, INSTANCE, ADD_MODS] as const) expect(screenAt(addressOf(screen))).toBe(screen);

  expect(sidebarOf(NEW_INSTANCE)).toBe("instances");
  expect(screenAt(MODDED)).toBe(NEW_INSTANCE);
  expect(sidebarOf(INSTANCE)).toBe("instances");
  expect(sidebarOf(ADD_MODS)).toBe("instances");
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
  for (const id of ["survival", "100%", "a/logs"]) {
    expect(partAt(addressOfInstance(id))).toBeUndefined();
    expect(partAt(addressOfInstance(id, "mods"))).toBe("mods");
    expect(partAt(addressOfInstance(id, "settings"))).toBe("settings");
    expect(partAt(addressOfInstance(id, "logs"))).toBe("logs");
    expect(instanceAt(addressOfInstance(id, "logs"))).toBe(id);
  }
  expect(partAt("#/instance/survival/nothing")).toBeUndefined();
  expect(instanceAt("#/instance")).toBe("");
  expect(instanceAt("#/instance/%")).toBe("");
});
