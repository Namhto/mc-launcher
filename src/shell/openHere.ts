import type { MouseEvent } from "react";

/**
 * Opens the screen of a link in this window, whatever key is held. The web view would open a new
 * window for Ctrl and Shift, which the launcher refuses, and save the page as a file for Alt.
 */
export function openHere(event: MouseEvent<HTMLAnchorElement>) {
  event.preventDefault();
  window.location.hash = event.currentTarget.hash;
}
