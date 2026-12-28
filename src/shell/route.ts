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

/** One instance. Its address goes on with the ID. */
export const INSTANCE = "instance";

/** The mods that an instance can have. Its address goes on with the ID of the instance. */
export const ADD_MODS = "add-mods";

/** What opens from a screen of the sidebar, whose item stays the current one, and which screen that is. */
const OPENS_FROM = { [NEW_INSTANCE]: "instances", [INSTANCE]: "instances", [ADD_MODS]: "instances", [SIGN_IN]: "account" } as const;

/** What the window can show. */
export type Place = Screen | keyof typeof OPENS_FROM;

/** Where a link to a screen leads. The part after the # never leaves the page. */
export const addressOf = (screen: Place) => `#/${screen}`;

/** Where a link to the start of an instance leads that will have mods. */
export const MODDED = `${addressOf(NEW_INSTANCE)}/modded`;

/** Whether the window came to the start of an instance by that link. */
export const asksForMods = () => window.location.hash === MODDED;

/** What the screen of an instance shows below its head. The first is what a link to the instance opens. A Vanilla
    instance has no mods and opens its settings. */
const INSTANCE_PARTS = ["mods", "settings", "logs"] as const;

export type InstancePart = (typeof INSTANCE_PARTS)[number];

/** Where a link to an instance leads. A folder made by hand can have any sign in its name. */
export const addressOfInstance = (id: string, part: InstancePart = INSTANCE_PARTS[0]) =>
  `${addressOf(INSTANCE)}/${encodeURIComponent(id)}${part === INSTANCE_PARTS[0] ? "" : `/${part}`}`;

/** Where a link to the mods leads that an instance can have. */
export const addressOfAddMods = (id: string) => `${addressOf(ADD_MODS)}/${encodeURIComponent(id)}`;

/** The ID in the address of an instance or of what opens from it, or nothing. */
export function instanceAt(hash: string): string {
  try {
    return decodeURIComponent(hash.split("/")[2] ?? "");
  } catch {
    return "";
  }
}

/** The part in the address of an instance. */
export const partAt = (hash: string): InstancePart =>
  INSTANCE_PARTS.find((part) => part === hash.split("/")[3]) ?? INSTANCE_PARTS[0];

export const addressOfLogs = (id: string) => addressOfInstance(id, "logs");

/** Says in the address that the settings are open, where a link to the instance leads to mods that it cannot have.
    A player who is on the way to another screen goes on: the address changes a moment before the screen does. */
export function settingsInstead(id: string) {
  const { hash } = window.location;
  if (screenAt(hash) === INSTANCE && instanceAt(hash) === id) window.location.replace(addressOfInstance(id, "settings"));
}

/** Opens the logs of an instance. */
export function goToLogs(id: string) {
  window.location.hash = addressOfLogs(id);
}

/** Opens a screen when something is done, without a link. */
export function goTo(screen: Place) {
  window.location.hash = addressOf(screen);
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

/** The ID of the instance whose screen is open now, or nothing. */
export function useInstanceId(): string {
  return useSyncExternalStore(onMove, () => instanceAt(window.location.hash));
}

/** The part of an instance that is open now. */
export function useInstancePart(): InstancePart {
  return useSyncExternalStore(onMove, () => partAt(window.location.hash));
}

/** The screen that is open now. */
export function useScreen(): Place {
  return useSyncExternalStore(onMove, () => screenAt(window.location.hash));
}
