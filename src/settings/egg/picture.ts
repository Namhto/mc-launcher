/** Every picture is a grid of this size. */
export const GRID = { width: 104, height: 50 };

/** What a letter of a picture stands for. src/tokens.css gives each role its colour in each theme, as --egg-<role>. */
export const ROLES: Record<string, string> = {
  b: "wood",
  d: "wood-shade",
  a: "skin",
  o: "copper",
  y: "glow",
  w: "pale",
  k: "ink",
  l: "accent-light",
  v: "accent",
  V: "accent-shade",
  m: "grey-light",
  g: "grey",
  s: "grey-shade",
  h: "ground-edge",
  e: "ground",
  f: "ground-shade",
  q: "hollow",
  "*": "star",
  "+": "star-faint",
  O: "moon-or-sun",
  D: "sunlight",
  W: "cloud",
  x: "sand-edge",
  z: "sand",
  Z: "sand-shade",
  u: "long-shadow",
  B: "beam",
  M: "beam-mid",
  F: "beam-far",
};

/** Lines of letters, from the top. A point and what is missing at the end of a line stay empty. */
type Drawing = string;

export interface Picture {
  /** The lower left corner of the speech bubble, in squares from that of the picture. */
  words: { left: number; bottom: number };
  /** What both themes show. */
  always?: Drawing;
  dark?: Drawing;
  light?: Drawing;
}

/** One path for each role in a drawing, made of the runs of its squares. */
export function paths(drawing: Drawing): [role: string, path: string][] {
  const found = new Map<string, string>();
  // It begins on a line of its own.
  for (const [y, line] of drawing.split("\n").slice(1).entries()) {
    for (const { 0: run, 1: letter, index } of line.matchAll(/([^.])\1*/g)) {
      const role = ROLES[letter!]!;
      found.set(role, `${found.get(role) ?? ""}M${index} ${y}h${run.length}v1h-${run.length}z`);
    }
  }
  return [...found];
}
