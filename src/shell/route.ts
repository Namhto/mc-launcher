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

/** The sign-in has the whole window, without the sidebar. */
export const SIGN_IN = "sign-in";

/** The start of an instance. */
export const NEW_INSTANCE = "new-instance";

/** One instance. Its address goes on with the ID. */
export const INSTANCE = "instance";

/** What opens from a screen of the sidebar, whose item stays the current one, and which screen that is. */
const OPENS_FROM = { [NEW_INSTANCE]: "instances", [INSTANCE]: "instances" } as const;

/** What the window can show. */
export type Place = Screen | typeof SIGN_IN | keyof typeof OPENS_FROM;

/** Where a link to a screen leads. The part after the # never leaves the page. */
export const addressOf = (screen: Place) => `#/${screen}`;

/** Where a link to an instance leads. A folder made by hand can have any sign in its name. */
export const addressOfInstance = (id: string) => `${addressOf(INSTANCE)}/${encodeURIComponent(id)}`;

/** The ID in the address of an instance, or nothing. */
export function instanceAt(hash: string): string {
  try {
    return decodeURIComponent(hash.split("/")[2] ?? "");
  } catch {
    return "";
  }
}

/** Opens a screen when something is done, without a link. */
export function goTo(screen: Place) {
  window.location.hash = addressOf(screen);
}

const isOpenedFrom = (name: string): name is keyof typeof OPENS_FROM => Object.hasOwn(OPENS_FROM, name);

/** The item of the sidebar that is the current one. */
export const sidebarOf = (place: Exclude<Place, typeof SIGN_IN>): Screen =>
  isOpenedFrom(place) ? OPENS_FROM[place] : place;

/** The screen an address names, or the first one when it names none. */
export function screenAt(hash: string): Place {
  const name = hash.split("/")[1];
  if (name && (name === SIGN_IN || isOpenedFrom(name))) return name;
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

/** The screen that is open now. */
export function useScreen(): Place {
  return useSyncExternalStore(onMove, () => screenAt(window.location.hash));
}
