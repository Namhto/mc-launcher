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

/** Where a link to a screen leads. The part after the # never leaves the page. */
export const addressOf = (screen: Screen) => `#/${screen}`;

/** The screen an address names, or the first one when it names none. */
export function screenAt(hash: string): Screen {
  const name = hash.split("/")[1];
  return SCREENS.find((screen) => screen === name) ?? SCREENS[0];
}

function onMove(moved: () => void) {
  window.addEventListener("hashchange", moved);
  return () => window.removeEventListener("hashchange", moved);
}

/** The screen that is open now. */
export function useScreen(): Screen {
  return useSyncExternalStore(onMove, () => screenAt(window.location.hash));
}
