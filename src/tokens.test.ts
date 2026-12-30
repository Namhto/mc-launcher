import { expect, test } from "vitest";
import windowSettings from "../src-tauri/tauri.conf.json";

const read = (files: Record<string, string>) => Object.entries(files);
const styles = read(
  import.meta.glob<string>("./**/*.css", { query: "?raw", import: "default", eager: true }),
);
const code = read(
  import.meta.glob<string>("./**/*.tsx", { query: "?raw", import: "default", eager: true }),
);

const TOKENS = "./tokens.css";
const withoutComments = (css: string) => css.replace(/\/\*.*?\*\//gs, "");
/** The dark theme, which is all there is at first, and what the light one has in its place. */
const [tokens, light] = withoutComments(styles.find(([file]) => file === TOKENS)![1])
  .split(':root[data-theme="light"]')
  .map((block) => new Map([...block.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(([, name, value]) => [name!, value!]))) as [
  Map<string, string>,
  Map<string, string>,
];

/** A colour written as a number or as a function. */
const COLOUR = /#[0-9a-f]{3,8}\b|\b(rgb|hsl|hwb|lab|lch|oklab|oklch|color|color-mix)a?\(/i;
/** The properties that take a colour, and the words they may have beside a token: no name of one. */
const COLOURED = /^(color|background|border|outline|fill|stroke|box-shadow|(background|(border|outline)(-[a-z]+)?|text-decoration)-color|border-(top|right|bottom|left))$/;
const WORDS = /^(px|deg|solid|dashed|none|inherit|transparent|currentcolor|canvas|canvastext|buttontext|selecteditem|selecteditemtext|repeating-linear-gradient)$/i;
/** The properties of type, spacing, place and shape. For these a number of its own is no better. */
const MEASURED =
  /^(font(-size|-weight|-family)?|line-height|letter-spacing|(row-|column-)?gap|(padding|margin)(-[a-z]+)*|border(-[a-z]+)*-radius|box-shadow|top|right|bottom|left|inset|outline-offset)$/;
/** 0 and a share of the whole, such as 70%, need no token. */
const NUMBER = /(^|[\s(,])-?(?!0(?![\d.]))[\d.]+(?!%|[\d.]*%)/;

/** What a style sheet writes out although there is a token for it, and tokens that do not exist. */
function problems(css: string): string[] {
  return [...withoutComments(css).matchAll(/([\w-]+):\s*([^;{}]+)[;}]/g)].flatMap(
    ([, property, value]) => {
      const unknown = [...value!.matchAll(/var\((--[\w-]+)/g)].some(([, name]) => !tokens.has(name!));
      const own = value!.replace(/var\(--[\w-]+\)/g, "");
      const literal =
        COLOUR.test(own) ||
        (COLOURED.test(property!) && (own.match(/[a-z][a-z-]*/gi) ?? []).some((word) => !WORDS.test(word))) ||
        (MEASURED.test(property!) && NUMBER.test(own)) ||
        (property === "font-family" && own.trim() !== "");
      return unknown || literal ? [`${property}: ${value!.trim()};`] : [];
    },
  );
}

test("every style sheet takes its colours, type, spacing and corners from the token file", () => {
  const others = styles.filter(([file]) => file !== TOKENS);

  expect(others.map(([file]) => file)).toContain("./tasks/tasks.css");
  expect(styles.filter(([, css]) => css.trim() === "")).toEqual([]);
  expect(others.flatMap(([file, css]) => problems(css).map((each) => `${file}: ${each}`))).toEqual(
    [],
  );
  // Nor does a component write a colour into its markup.
  const drawn = code.filter(([file]) => !file.endsWith(".test.tsx"));
  expect(drawn.filter(([, text]) => /["'`]#[0-9a-f]{3,8}["'`]|\b(rgb|hsl)a?\(/i.test(text)).map(([file]) => file)).toEqual([]);
});

test("a value that is written out is noticed", () => {
  const wrong = [
    "color: #fff;",
    "background: rgb(0 0 0 / 45%);",
    "color: teal;",
    "background: mediumseagreen;",
    "border: 1px solid orange;",
    "border: 1px solid #3a3f4c;",
    "font-size: 13px;",
    "font-weight: 600;",
    "font-family: Arial;",
    "padding: 0 14px;",
    "margin-top: -4px;",
    "gap: 0.5rem;",
    "border-radius: 4px;",
    "top: 13px;",
    "outline-offset: 2px;",
    "color: var(--no-such-token);",
  ];
  const right = [
    "color: var(--text);",
    "margin: 0;",
    "margin-left: 70%;",
    "padding: 0 var(--space-4);",
    "border: 1px solid var(--line);",
    "font: inherit;",
    "background: transparent;",
    "left: calc(var(--sidebar-width) + var(--space-4));",
    "width: 32px;",
  ];

  expect(problems(`a { ${[...wrong, ...right].join(" ")} }`)).toEqual(wrong);
  // The last one of a block may go without its semicolon.
  expect(problems("a { color: teal }")).toEqual(["color: teal;"]);
});

test("the light theme only has other values for what the dark one has", () => {
  expect(light.size).toBeGreaterThan(0);
  expect([...light.keys()].filter((name) => !tokens.has(name))).toEqual([]);
  // The tests below measure the dark one.
  expect(tokens.get("--egg-pale")).not.toBe(light.get("--egg-pale"));
});

test("no list of values is the native one", () => {
  const native = /<(select|datalist)\b|createElement\(["'](select|datalist)/;
  expect(["<select>", "<select value={value}>", 'createElement("select")'].every((text) => native.test(text))).toBe(true);

  expect(code.filter(([, text]) => native.test(text)).map(([file]) => file)).toEqual([]);
  expect(styles.filter(([, css]) => /(^|[\s,>])select\b/.test(withoutComments(css))).map(([file]) => file)).toEqual([]);
});

test("the window has its colour before the page is there", () => {
  const colour = windowSettings.app.windows[0]!.backgroundColor;

  expect(colour.toLowerCase()).toBe(tokens.get("--window"));
});

test("the window below a question has the colour that it looks like", () => {
  const parts = (name: string) => tokens.get(name)!.match(/[0-9a-f]{2}/g)!.map((part) => parseInt(part, 16));
  const window = parts("--window");
  const above = parts("--behind");
  const share = above[3]! / 255;
  const mixed = window.map((part, at) => Math.round(above[at]! * share + part * (1 - share)));

  expect(parts("--window-behind")).toEqual(mixed);
});

/** How bright a colour is, as WCAG 2 defines it. */
function luminance(hex: string): number {
  const [red, green, blue] = [1, 3, 5].map((at) => {
    const share = parseInt(hex.slice(at, at + 2), 16) / 255;
    return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red! + 0.7152 * green! + 0.0722 * blue!;
}

function contrast(one: string, other: string): number {
  const [dark, light] = [one, other].map(luminance).sort((a, b) => a - b);
  return (light! + 0.05) / (dark! + 0.05);
}

test("text can be read on every background it stands on", () => {
  expect(contrast("#ffffff", "#000000")).toBe(21);

  const pairs = [
    ...["--window", "--sidebar", "--surface", "--tile", "--hover", "--raised", "--accent-soft", "--section", "--section-hover"].flatMap(
      (background) => [["--text", background] as const, ["--muted", background] as const],
    ),
    ["--text", "--line"] as const,
    ["--danger", "--line"] as const,
    ["--accent", "--section"] as const,
    ["--accent", "--section-hover"] as const,
    ["--on-accent", "--accent"] as const,
    ["--on-accent", "--accent-hover"] as const,
    ["--on-accent", "--attention"] as const,
    ["--attention", "--surface"] as const,
    ["--attention", "--sidebar"] as const,
    ["--attention", "--hover"] as const,
    ["--attention", "--raised"] as const,
    ["--attention", "--accent-soft"] as const,
    ["--attention", "--attention-soft"] as const,
    ["--danger", "--surface"] as const,
    ["--danger", "--raised"] as const,
  ];
  const weak = pairs.filter(
    ([text, background]) => contrast(tokens.get(text)!, tokens.get(background)!) < 4.5,
  );
  expect(weak).toEqual([]);

  // The ring around what has the keyboard is no text, and needs 3 to 1.
  for (const background of ["--window", "--sidebar", "--surface", "--section", "--raised"]) {
    expect(contrast(tokens.get("--accent-hover")!, tokens.get(background)!)).toBeGreaterThan(3);
    // Nor is the scrollbar.
    expect(contrast(tokens.get("--bar")!, tokens.get(background)!)).toBeGreaterThan(3);
  }
  expect(contrast(tokens.get("--bar")!, tokens.get("--log")!)).toBeGreaterThan(3);
});
