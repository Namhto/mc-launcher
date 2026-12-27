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

/** Opens from Instances, and belongs to it in the sidebar. */
export const NEW_INSTANCE = "new-instance";

/** What the window can show. */
export type Place = Screen | typeof SIGN_IN | typeof NEW_INSTANCE;

/** Where a link to a screen leads. The part after the # never leaves the page. */
export const addressOf = (screen: Place) => `#/${screen}`;

/** Opens a screen when something is done, without a link. */
export function goTo(screen: Place) {
  window.location.hash = addressOf(screen);
}

/** The screen an address names, or the first one when it names none. */
export function screenAt(hash: string): Place {
  const name = hash.split("/")[1];
  if (name === SIGN_IN || name === NEW_INSTANCE) return name;
  return SCREENS.find((screen) => screen === name) ?? SCREENS[0];
}

function onMove(moved: () => void) {
  window.addEventListener("hashchange", moved);
  return () => window.removeEventListener("hashchange", moved);
}

/** The screen that is open now. */
export function useScreen(): Place {
  return useSyncExternalStore(onMove, () => screenAt(window.location.hash));
}
