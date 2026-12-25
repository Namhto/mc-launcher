/**
 * What a screen shows only in its details: a folder path, an ID, a hash, or the name of a build such
 * as "fabric-loader-0.16.14-1.21.11" or "0.16.14+build.3".
 */
export const TECHNICAL = new RegExp(
  [
    /[a-z]:[\\/]/, // C:\Games
    /\\\w/, // \\server\games and instances\fabric
    /%\w+%/, // %APPDATA%
    /(^|\s)(~|\.{1,2})?\/\w+/, // /home/player and ~/games
    /\b[0-9a-f]{8}-[0-9a-f]{4}-/,
    /\b[0-9a-f]{32,}\b/,
    /[a-z]-\d+(\.\d+)+-\w/,
    /\d\+\w/,
  ]
    .map((each) => each.source)
    .join("|"),
  "i",
);
