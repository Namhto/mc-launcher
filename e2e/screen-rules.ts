import type { Page } from "playwright-core";

/**
 * The actions whose filled button can be seen on the screen and pressed, each once. A screen has one at
 * most: it may repeat on each card or row, such as Play on Instances.
 */
export async function filledActions(page: Page) {
  const buttons = page.locator("main .button-primary:not([aria-disabled=true])").filter({ visible: true });
  return [...new Set(await buttons.allInnerTexts())];
}

/**
 * What a screen shows only in its details: a folder path, an ID, a hash, or the name of a build such
 * as "fabric-loader-0.16.14-1.21.11" or "0.16.14+build.3".
 */
export const TECHNICAL = new RegExp(
  [
    /\b[a-z]:[\\/]/, // C:\Games, and not https://
    /\\\w/, // \\server\games and instances\fabric
    /%\w+%/, // %APPDATA%
    /~\/\w|(^|[\s("'])(\/\w+|\.{1,2})\/\w/, // ~/games, /home/player and ../mods
    /\b[0-9a-f]{8}-[0-9a-f]{4}-/,
    /\b[0-9a-f]{32,}\b/,
    /(fabric|quilt|forge|loader)[a-z-]*-\d|\d-(neo)?forge/, // fabric-loader-0.16.14
    /\.\d+\+\w/, // 0.16.14+build.3
  ]
    .map((each) => each.source)
    .join("|"),
  "i",
);
