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
const tokens = new Map(
  [...withoutComments(styles.find(([file]) => file === TOKENS)![1]).matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(
    ([, name, value]) => [name!, value!],
  ),
);

/** A colour written out, instead of the name of one. */
const COLOUR = /#[0-9a-f]{3,8}\b|\b(rgb|hsl|hwb|lab|lch|oklab|oklch|color)a?\(|\b(white|black|red|gr[ae]y)\b/i;
/** The properties of type, spacing and shape. For these a number of its own is no better. */
const MEASURED =
  /^(font(-size|-weight|-family)?|line-height|letter-spacing|(row-|column-)?gap|(padding|margin)(-[a-z]+)*|border(-[a-z]+)*-radius|box-shadow)$/;
/** 0 and a share of the whole, such as 70%, need no token. */
const NUMBER = /(^|[\s(,])-?(?!0(?![\d.]))[\d.]+(?!%|[\d.]*%)/;

/** What a style sheet writes out although there is a token for it, and tokens that do not exist. */
function problems(css: string): string[] {
  return [...withoutComments(css).matchAll(/([\w-]+):\s*([^;{}]+);/g)].flatMap(
    ([declaration, property, value]) => {
      const unknown = [...value!.matchAll(/var\((--[\w-]+)/g)].some(([, name]) => !tokens.has(name!));
      const own = value!.replace(/var\(--[\w-]+\)/g, "");
      const literal =
        COLOUR.test(own) ||
        (MEASURED.test(property!) && NUMBER.test(own)) ||
        (property === "font-family" && own.trim() !== "");
      return unknown || literal ? [declaration] : [];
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
  expect(drawn.filter(([, text]) => /["'`]#[0-9a-f]{3,8}["'`]/i.test(text)).map(([file]) => file)).toEqual([]);
});

test("a value that is written out is noticed", () => {
  const wrong = [
    "color: #fff;",
    "background: rgb(0 0 0 / 45%);",
    "border: 1px solid #3a3f4c;",
    "font-size: 13px;",
    "font-weight: 600;",
    "font-family: Arial;",
    "padding: 0 14px;",
    "margin-top: -4px;",
    "gap: 0.5rem;",
    "border-radius: 4px;",
    "color: var(--no-such-token);",
  ];
  const right = [
    "color: var(--text);",
    "margin: 0;",
    "margin-left: 70%;",
    "padding: 0 var(--space-4);",
    "border: 1px solid var(--line);",
    "font: inherit;",
    "width: 32px;",
  ];

  expect(problems(`a { ${[...wrong, ...right].join(" ")} }`)).toEqual(wrong);
});

test("the window has its colour before the page is there", () => {
  const colour = windowSettings.app.windows[0]!.backgroundColor;

  expect(colour.toLowerCase()).toBe(tokens.get("--window"));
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
    ...["--window", "--sidebar", "--surface", "--tile", "--hover", "--current", "--accent-soft"].flatMap(
      (background) => [["--text", background] as const, ["--muted", background] as const],
    ),
    ["--on-accent", "--accent"] as const,
    ["--on-accent", "--accent-hover"] as const,
    ["--attention", "--surface"] as const,
    ["--attention", "--sidebar"] as const,
    ["--attention", "--hover"] as const,
    ["--attention", "--accent-soft"] as const,
    ["--attention", "--attention-soft"] as const,
    ["--danger", "--surface"] as const,
    ["--danger", "--current"] as const,
  ];
  const weak = pairs.filter(
    ([text, background]) => contrast(tokens.get(text)!, tokens.get(background)!) < 4.5,
  );
  expect(weak).toEqual([]);

  // The ring around what has the keyboard is no text, and needs 3 to 1.
  for (const background of ["--window", "--sidebar", "--surface"]) {
    expect(contrast(tokens.get("--accent-hover")!, tokens.get(background)!)).toBeGreaterThan(3);
  }
});
