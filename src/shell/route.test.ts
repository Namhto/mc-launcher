import { expect, test } from "vitest";
import { ADD_MODS, ADD_PACKS, ADD_SHADERS, ADD_TO_PRESET, addressOf, addressOfAddToPreset, addressOfApplyPreset, addressOfApplyTo, addressOfChoiceFor, addressOfInstance, addressOfNewWith, addressOfPreset, addressOfWorld, APPLY_PRESET, APPLY_TO_INSTANCE, idAt, INSTANCE, isChoiceAt, isFromListAt, MODDED, NEW_INSTANCE, NEW_IN_PLACE, NEW_WITH_PRESET, partAt, PRESET, presetAt, presetPartAt, screenAt, SCREENS, sidebarOf, SIGN_IN, worldAt } from "./route";

test("an address leads to its screen, and any other to the instances", () => {
  for (const screen of [...SCREENS, SIGN_IN, NEW_INSTANCE, NEW_WITH_PRESET, INSTANCE, ADD_MODS, ADD_PACKS, ADD_SHADERS, PRESET, ADD_TO_PRESET, APPLY_PRESET, APPLY_TO_INSTANCE] as const) expect(screenAt(addressOf(screen))).toBe(screen);

  expect(sidebarOf(NEW_INSTANCE)).toBe("instances");
  expect(screenAt(MODDED)).toBe(NEW_INSTANCE);
  expect(sidebarOf(INSTANCE)).toBe("instances");
  expect(sidebarOf(ADD_MODS)).toBe("instances");
  expect(sidebarOf(ADD_PACKS)).toBe("instances");
  expect(sidebarOf(ADD_SHADERS)).toBe("instances");
  expect(sidebarOf(PRESET)).toBe("presets");
  expect(sidebarOf(ADD_TO_PRESET)).toBe("presets");
  expect(sidebarOf(APPLY_PRESET)).toBe("presets");
  expect(sidebarOf(NEW_WITH_PRESET)).toBe("presets");
  expect(sidebarOf(NEW_IN_PLACE)).toBe("instances");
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
    expect(partAt(addressOfInstance(id, "shader-packs"))).toBe("shader-packs");
    expect(partAt(addressOfInstance(id, "logs"))).toBe("logs");
    const world = addressOfWorld("survival", id);
    expect([idAt(world), partAt(world), worldAt(world)]).toEqual(["survival", "worlds", id]);
    expect(worldAt(addressOfInstance(id, "worlds"))).toBeUndefined();
    expect(idAt(addressOfInstance(id, "logs"))).toBe(id);
  }
  expect(partAt("#/instance/survival/nothing")).toBeUndefined();
  expect(idAt("#/instance")).toBe("");
  expect(idAt("#/instance/%")).toBe("");
});

test("the address of a preset has the name of its file, whatever it is", () => {
  for (const id of ["my-mods", "my mods", "100%", "a#b", "été"]) {
    expect(screenAt(addressOfPreset(id))).toBe(PRESET);
    expect(idAt(addressOfPreset(id))).toBe(id);
    expect(presetPartAt(addressOfPreset(id))).toBeUndefined();
    expect(idAt(addressOfPreset(id, "settings"))).toBe(id);
    expect(presetPartAt(addressOfPreset(id, "settings"))).toBe("settings");
    expect(screenAt(addressOfAddToPreset(id, "shader-packs"))).toBe(ADD_TO_PRESET);
    expect(idAt(addressOfAddToPreset(id, "shader-packs"))).toBe(id);
    expect(presetPartAt(addressOfAddToPreset(id, "shader-packs"))).toBe("shader-packs");
    expect(screenAt(addressOfApplyPreset(id))).toBe(APPLY_PRESET);
    expect(idAt(addressOfApplyPreset(id))).toBe(id);
    expect(isFromListAt(addressOfApplyPreset(id))).toBe(false);
    expect([screenAt, idAt, isFromListAt].map((read) => read(addressOfApplyPreset(id, "list")))).toEqual([APPLY_PRESET, id, true]);
    expect(screenAt(addressOfApplyTo(id))).toBe(APPLY_TO_INSTANCE);
    expect(idAt(addressOfApplyTo(id))).toBe(id);
    expect(presetAt(addressOfApplyTo("an instance"))).toBeUndefined();
    expect(idAt(addressOfApplyTo("an instance", id))).toBe("an instance");
    expect(presetAt(addressOfApplyTo("an instance", id))).toBe(id);
    const choice = addressOfChoiceFor("an instance", id);
    expect([screenAt(choice), idAt(choice), presetAt(choice), isChoiceAt(choice)]).toEqual([APPLY_TO_INSTANCE, "an instance", id, true]);
    expect(isChoiceAt(addressOfApplyTo("an instance", id))).toBe(false);
    expect(screenAt(addressOfNewWith(id))).toBe(NEW_WITH_PRESET);
    expect(idAt(addressOfNewWith(id))).toBe(id);
    expect([screenAt(addressOfNewWith(id, "of")), idAt(addressOfNewWith(id, "of")), presetAt(addressOfNewWith(id, "of"))]).toEqual([NEW_IN_PLACE, "of", id]);
  }
});
