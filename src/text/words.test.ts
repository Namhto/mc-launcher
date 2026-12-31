import { expect, test } from "vitest";
import conventions from "../../docs/knowledge/ui-conventions.md?raw";
import core from "../../text/en/core.json";
import ui from "../../text/en/ui.json";

/** Every text for the player, each form of those that count. */
const texts = [...Object.entries(ui), ...Object.entries(core)].flatMap(([key, entry]) =>
  (typeof entry === "string" ? [entry] : Object.values(entry)).map((text) => [key, text] as const),
);

/** The word list of the launcher: the table under "Fixed wording". */
const rows = [...conventions.matchAll(/^\| Use \| Not \| Notes \|\n.*\n((?:\|.*\n)+)/gm)]
  .flatMap(([, table]) => table!.trim().split("\n"))
  .map((row) => row.split("|").map((cell) => cell.trim()));
/** The words that no text may use. One with a note in brackets is wrong in one place only. */
const wrong = rows.flatMap(([, , not]) => not!.split(", ")).filter((word) => word && !word.includes("("));

const uses = (text: string, word: string) => new RegExp(`\\b${word}\\b`, "i").test(text);

test("the word list names the terms of the launcher", () => {
  expect(rows.map(([, use]) => use)).toEqual(
    expect.arrayContaining(["Instance", "Vanilla", "Preset", "Modpack", "Data pack", "Data packs", "Logs", "More options"]),
  );
  expect(wrong).toEqual(expect.arrayContaining(["Advanced", "Console", "Roll back"]));
});

test("no text uses a word that the list rules out", () => {
  expect(uses("Open the console.", "Console")).toBe(true);
  expect(texts.flatMap(([key, text]) => wrong.filter((word) => uses(text, word)).map((word) => `${key}: ${word}`))).toEqual([]);
});

// A new name goes into this list only when no folder path, build name, ID or hash can stand there:
// those belong into a Detail. The one message that names a folder is an exception the user decided on.
test("no text has a place for a technical value", () => {
  const plain = "answer by clock code count day done file first height hours last left minutes mod most name names one other others parts percent place preset said service size task time total unlock used version when width world".split(" ");
  const others = texts.flatMap(([key, text]) =>
    [...text.matchAll(/\{([^{}]+)\}/g)].filter(([, name]) => !plain.includes(name!)).map(([place]) => key + place),
  );

  expect(others).toEqual(["folder.unusable{folder}"]);
});
