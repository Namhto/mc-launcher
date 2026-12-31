import { useSyncExternalStore } from "react";

/** The screens of the sidebar, from its top to its bottom. The first is the one a start opens. */
export const SCREENS = [
  "instances",
  "presets",
  "modpacks",
  "servers",
  "screenshots",
  "settings",
  "account",
] as const;

export type Screen = (typeof SCREENS)[number];

/** The sign-in, which is there in place of the account while nobody is signed in. */
export const SIGN_IN = "sign-in";

/** The start of an instance. */
export const NEW_INSTANCE = "new-instance";

/** The same for a player who comes from a preset. Its address goes on with the ID of the preset. */
export const NEW_WITH_PRESET = "new-with-preset";

/** The same for a player who came from an instance to the presets. Its address goes on with the ID of the instance and that of the preset. */
export const NEW_IN_PLACE = "new-in-place-of";

/** One instance. Its address goes on with the ID. */
export const INSTANCE = "instance";

/** The mods that an instance can have. Its address goes on with the ID of the instance. */
export const ADD_MODS = "add-mods";

/** The resource packs that an instance can have. Its address goes on with the ID of the instance. */
export const ADD_PACKS = "add-resource-packs";

/** The same for shader packs. */
export const ADD_SHADERS = "add-shader-packs";

/** One preset. Its address goes on with the ID. */
export const PRESET = "preset";

/** The mods or the packs that a preset can have. Its address goes on with the ID of the preset and with the part of it that they go into. */
export const ADD_TO_PRESET = "add-to-preset";

/** What a preset will do to an instance. Its address goes on with the ID of the preset. */
export const APPLY_PRESET = "apply-preset";

/** The same for a player who comes from an instance. Its address goes on with the ID of that one. */
export const APPLY_TO_INSTANCE = "apply-to-instance";

/** What opens from a screen of the sidebar, whose item stays the current one, and which screen that is. */
const OPENS_FROM = {
  [NEW_INSTANCE]: "instances",
  [INSTANCE]: "instances",
  [ADD_MODS]: "instances",
  [ADD_PACKS]: "instances",
  [ADD_SHADERS]: "instances",
  [APPLY_TO_INSTANCE]: "instances",
  [NEW_IN_PLACE]: "instances",
  [PRESET]: "presets",
  [ADD_TO_PRESET]: "presets",
  [APPLY_PRESET]: "presets",
  [NEW_WITH_PRESET]: "presets",
  [SIGN_IN]: "account",
} as const;

/** What the window can show. */
export type Place = Screen | keyof typeof OPENS_FROM;

/** Where a link to a screen leads. The part after the # never leaves the page. */
export const addressOf = (screen: Place) => `#/${screen}`;

/** Where a link to the start of an instance leads that will have mods. */
export const MODDED = `${addressOf(NEW_INSTANCE)}/modded`;

/** Whether the window came to the start of an instance by that link. */
export const asksForMods = () => window.location.hash === MODDED;

/** Where a link to the start of an instance leads that begins with this preset. `from` is the instance that the player came from. */
export const addressOfNewWith = (preset: string, from?: string) =>
  from === undefined ? `${addressOf(NEW_WITH_PRESET)}/${encodeURIComponent(preset)}` : `${addressOf(NEW_IN_PLACE)}/${encodeURIComponent(from)}/${encodeURIComponent(preset)}`;

/** What the screen of an instance shows below its head. The Java options open from the settings. */
const INSTANCE_PARTS = ["mods", "resource-packs", "shader-packs", "worlds", "settings", "java", "logs"] as const;

export type InstancePart = (typeof INSTANCE_PARTS)[number];

/** Where a link to an instance leads. Without a part the screen chooses one that suits the instance. A folder made by
    hand can have any sign in its name. */
export const addressOfInstance = (id: string, part?: InstancePart) =>
  `${addressOf(INSTANCE)}/${encodeURIComponent(id)}${part ? `/${part}` : ""}`;

/** Where a link to one world of an instance leads. The Worlds tab shows it. */
export const addressOfWorld = (id: string, folder: string) => `${addressOfInstance(id, "worlds")}/${encodeURIComponent(folder)}`;

/** The folder of the world in the address of an instance, or nothing. */
export const worldAt = (hash: string): string | undefined => (partAt(hash) === "worlds" ? decoded(hash.split("/")[4]) || undefined : undefined);

/** Where a link to the sign-in leads for a player who comes back to this instance, and to this part of it. */
export const addressOfSignIn = (id: string, part?: InstancePart) => `${addressOf(SIGN_IN)}/${encodeURIComponent(id)}${part ? `/${part}` : ""}`;

/** Where a link to the mods leads that an instance can have. */
export const addressOfAddMods = (id: string) => `${addressOf(ADD_MODS)}/${encodeURIComponent(id)}`;

/** Where a link to the packs leads that an instance can have. */
export const addressOfBrowse = (packs: typeof ADD_PACKS | typeof ADD_SHADERS, id: string) => `${addressOf(packs)}/${encodeURIComponent(id)}`;

/** What the screen of a preset shows below its head. */
const PRESET_PARTS = ["mods", "resource-packs", "shader-packs", "settings"] as const;

export type PresetPart = (typeof PRESET_PARTS)[number];

/** The parts that hold what the preset brings. */
export type PresetShelf = Exclude<PresetPart, "settings">;

/** Where a link to a preset leads. Without a part the screen chooses one that suits the preset. */
export const addressOfPreset = (id: string, part?: PresetPart) =>
  `${addressOf(PRESET)}/${encodeURIComponent(id)}${part ? `/${part}` : ""}`;

/** Where a link to the mods or the packs leads that a preset can have. */
export const addressOfAddToPreset = (id: string, shelf: PresetShelf) => `${addressOf(ADD_TO_PRESET)}/${encodeURIComponent(id)}/${shelf}`;

/** Where a link leads that applies a preset. From the list of the presets the way back leads there again. */
export const addressOfApplyPreset = (id: string, from?: "list") => `${addressOf(APPLY_PRESET)}/${encodeURIComponent(id)}${from ? `/${from}` : ""}`;

/** Whether the list of the presets is where the open screen was opened from. */
export const isFromListAt = (hash: string): boolean => hash.split("/")[3] === "list";

/** Where a link leads that applies a preset to this instance: this one, or the one that the player chooses there. */
export const addressOfApplyTo = (id: string, preset?: string) =>
  `${addressOf(APPLY_TO_INSTANCE)}/${encodeURIComponent(id)}${preset === undefined ? "" : `/${encodeURIComponent(preset)}`}`;

/** Where a link leads that comes back to that choice for an instance, with the preset that the player had chosen. */
export const addressOfChoiceFor = (id: string, preset: string) => `${addressOfApplyTo(id, preset)}/chosen`;

/** Whether the preset in the address is one that the player can still change. */
export const isChoiceAt = (hash: string): boolean => hash.split("/")[4] === "chosen";

/** Opens a preset, such as one that was just made. */
export function goToPreset(id: string) {
  window.location.hash = addressOfPreset(id);
}

/** The ID in the address of an instance or a preset, of what opens from it or of the instances with a new one, or nothing. */
export const idAt = (hash: string): string => decoded(hash.split("/")[2]);

/** The preset in the address of an instance that gets one, or nothing. */
export const presetAt = (hash: string): string | undefined => decoded(hash.split("/")[3]) || undefined;

function decoded(part = ""): string {
  try {
    return decodeURIComponent(part);
  } catch {
    return "";
  }
}

/** The part in the address of an instance, when it names one. */
export const partAt = (hash: string): InstancePart | undefined => INSTANCE_PARTS.find((part) => part === hash.split("/")[3]);

/** The part in the address of a preset, when it names one. */
export const presetPartAt = (hash: string): PresetPart | undefined => PRESET_PARTS.find((part) => part === hash.split("/")[3]);

export const addressOfLogs = (id: string) => addressOfInstance(id, "logs");

/** Says in the address which part is open, where the link to the instance named none. A player who is on the way to
    another screen goes on: the address changes a moment before the screen does. */
export function nameThePart(id: string, part: InstancePart) {
  if (window.location.hash === addressOfInstance(id)) window.location.replace(addressOfInstance(id, part));
}

/** Opens the logs of an instance. */
export function goToLogs(id: string) {
  window.location.hash = addressOfLogs(id);
}

/** Opens an instance, such as one that was just made. */
export function goToInstance(id: string, part?: InstancePart) {
  window.location.hash = addressOfInstance(id, part);
}

/** Opens an instance in the place of the screen that is open, which Back does not lead to any more. */
export function goBackToInstance(id: string, part?: InstancePart) {
  window.location.replace(addressOfInstance(id, part));
}

/** Opens one world of an instance. */
export function goToWorld(id: string, folder: string) {
  window.location.hash = addressOfWorld(id, folder);
}

/** Opens the mods that an instance can have. */
export function goToAddMods(id: string) {
  window.location.hash = addressOfAddMods(id);
}

/** Opens the choice of a preset for an instance, or this preset for it. */
export function goToApplyTo(id: string, preset?: string) {
  window.location.hash = addressOfApplyTo(id, preset);
}

/** Opens a screen when something is done, without a link. */
export function goTo(screen: Place) {
  window.location.hash = addressOf(screen);
}

/** Opens the instances, where the one that was just made gets the keyboard. */
export function goToNew(id: string) {
  window.location.hash = `${addressOf("instances")}/${encodeURIComponent(id)}`;
}

/** Opens a screen in the place of the one that is open, which Back does not lead to any more. */
export function goInstead(screen: Place) {
  window.location.replace(addressOf(screen));
}

const isOpenedFrom = (name: string): name is keyof typeof OPENS_FROM => Object.hasOwn(OPENS_FROM, name);

/** The item of the sidebar that is the current one. */
export const sidebarOf = (place: Place): Screen =>
  isOpenedFrom(place) ? OPENS_FROM[place] : place;

/** The screen an address names, or the first one when it names none. */
export function screenAt(hash: string): Place {
  const name = hash.split("/")[1];
  if (name && isOpenedFrom(name)) return name;
  return SCREENS.find((screen) => screen === name) ?? SCREENS[0];
}

function onMove(moved: () => void) {
  window.addEventListener("hashchange", moved);
  return () => window.removeEventListener("hashchange", moved);
}

/** The ID of the instance or the preset that the open screen is about, or nothing. */
export function useShownId(): string {
  return useSyncExternalStore(onMove, () => idAt(window.location.hash));
}

/** The preset that the open screen begins with, or nothing. */
export function useGivenPreset(): string | undefined {
  return useSyncExternalStore(onMove, () => presetAt(window.location.hash));
}

/** The same for the address of the window. */
export function useIsFromList(): boolean {
  return useSyncExternalStore(onMove, () => isFromListAt(window.location.hash));
}

/** Whether the player can still choose another preset than the one that the open screen begins with. */
export function useIsChoice(): boolean {
  return useSyncExternalStore(onMove, () => isChoiceAt(window.location.hash));
}

/** The ID of the instance that was just made, while the instances are open for it. */
export function useNewInstanceId(): string {
  return useSyncExternalStore(onMove, () => (screenAt(window.location.hash) === "instances" ? idAt(window.location.hash) : ""));
}

/** The part of an instance that is open now. */
export function useInstancePart(): InstancePart | undefined {
  return useSyncExternalStore(onMove, () => partAt(window.location.hash));
}

/** The folder of the world that is open now, or nothing. */
export function useShownWorld(): string | undefined {
  return useSyncExternalStore(onMove, () => worldAt(window.location.hash));
}

/** The part of a preset that is open now. */
export function usePresetPart(): PresetPart | undefined {
  return useSyncExternalStore(onMove, () => presetPartAt(window.location.hash));
}

/** The screen that is open now. */
export function useScreen(): Place {
  return useSyncExternalStore(onMove, () => screenAt(window.location.hash));
}
