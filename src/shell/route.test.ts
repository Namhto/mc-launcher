import { expect, test } from "vitest";
import { ADD_MODS, ADD_PACKS, ADD_TO_PRESET, addressOf, addressOfAddToPreset, addressOfApplyPreset, addressOfApplyTo, addressOfInstance, addressOfNewWith, addressOfPreset, APPLY_PRESET, APPLY_TO_INSTANCE, idAt, INSTANCE, MODDED, nameThePreset, NEW_INSTANCE, partAt, presetAt, screenAt, SCREENS, sidebarOf, SIGN_IN } from "./route";

test("an address leads to its screen, and any other to the instances", () => {
  for (const screen of [...SCREENS, SIGN_IN, NEW_INSTANCE, INSTANCE, ADD_MODS, ADD_PACKS, ADD_TO_PRESET, APPLY_PRESET, APPLY_TO_INSTANCE] as const) expect(screenAt(addressOf(screen))).toBe(screen);

  expect(sidebarOf(NEW_INSTANCE)).toBe("instances");
  expect(screenAt(MODDED)).toBe(NEW_INSTANCE);
  expect(sidebarOf(INSTANCE)).toBe("instances");
  expect(sidebarOf(ADD_MODS)).toBe("instances");
  expect(sidebarOf(ADD_PACKS)).toBe("instances");
  expect(sidebarOf(ADD_TO_PRESET)).toBe("presets");
  expect(sidebarOf(APPLY_PRESET)).toBe("presets");
  expect(sidebarOf(APPLY_TO_INSTANCE)).toBe("instances");
  expect(sidebarOf("settings")).toBe("settings");
  expect(screenAt("#/presets/42")).toBe("presets");
  for (const other of ["", "#", "#/", "#presets", "#/Presets", "#/presetsx", "#/nothing", "#/constructor"]) {
    expect(screenAt(other)).toBe("instances");
  }
});

test("the address of an instance has the name of its folder, whatever it is", () => {
  for (const id of ["survival", "survival - Copy", "100%", "a#b", "été"]) {
    expect(screenAt(addressOfInstance(id))).toBe(INSTANCE);
    expect(idAt(addressOfInstance(id))).toBe(id);
  }
  for (const id of ["survival", "100%", "a/logs"]) {
    expect(partAt(addressOfInstance(id))).toBeUndefined();
    expect(partAt(addressOfInstance(id, "mods"))).toBe("mods");
    expect(partAt(addressOfInstance(id, "settings"))).toBe("settings");
    expect(partAt(addressOfInstance(id, "resource-packs"))).toBe("resource-packs");
    expect(partAt(addressOfInstance(id, "logs"))).toBe("logs");
    expect(idAt(addressOfInstance(id, "logs"))).toBe(id);
  }
  expect(partAt("#/instance/survival/nothing")).toBeUndefined();
  expect(idAt("#/instance")).toBe("");
  expect(idAt("#/instance/%")).toBe("");
});

test("the address of a preset has the name of its file, whatever it is", () => {
  for (const id of ["my-mods", "my mods", "100%", "a#b", "été"]) {
    expect(screenAt(addressOfPreset(id))).toBe("presets");
    expect(idAt(addressOfPreset(id))).toBe(id);
    expect(screenAt(addressOfAddToPreset(id))).toBe(ADD_TO_PRESET);
    expect(idAt(addressOfAddToPreset(id))).toBe(id);
    expect(screenAt(addressOfApplyPreset(id))).toBe(APPLY_PRESET);
    expect(idAt(addressOfApplyPreset(id))).toBe(id);
    expect(screenAt(addressOfApplyTo(id))).toBe(APPLY_TO_INSTANCE);
    expect(idAt(addressOfApplyTo(id))).toBe(id);
    expect(presetAt(addressOfApplyTo("an instance"))).toBeUndefined();
    expect(idAt(addressOfApplyTo("an instance", id))).toBe("an instance");
    expect(presetAt(addressOfApplyTo("an instance", id))).toBe(id);
    expect(screenAt(addressOfNewWith(id))).toBe(NEW_INSTANCE);
    expect(presetAt(addressOfNewWith(id))).toBe(id);
  }
});

test("the shown preset goes into the address only while the presets are open", () => {
  const after = (hash: string, before: string) => {
    window.location.hash = hash;
    nameThePreset("b", before);
    return window.location.hash;
  };
  expect(after("#/presets", "")).toBe("#/presets/b");
  expect(after("#/presets/a%20c", "a c")).toBe("#/presets/b");
  // The player has pressed something else a moment ago, and the screen does not know it yet.
  expect(after("#/settings", "")).toBe("#/settings");
  expect(after("#/presets/other", "a")).toBe("#/presets/other");
  window.location.hash = "";
});
