import { afterEach, expect, test, vi } from "vitest";
import english from "../../text/en/ui.json";
import { putIn, say, sayAround } from "./say";

const code = Object.entries(
  import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}"], {
    query: "?raw",
    import: "default",
    eager: true,
  }),
);

afterEach(() => vi.unstubAllGlobals());

test("a text comes from the file, with its values in it", () => {
  expect(say("task.cancel")).toBe("Cancel");
  expect(say("task.cancel-which", { task: "Backup" })).toBe("Cancel Backup");
});

test("a number chooses the form of a text that counts", () => {
  expect(say("tasks.running-count", { count: 0 })).toBe("0 tasks running");
  expect(say("tasks.running-count", { count: 1 })).toBe("1 task running");
  expect(say("tasks.running-count", { count: 2 })).toBe("2 tasks running");
  // It need not stand in the text.
  expect(say("apply.there.line", { count: 1 })).toBe("It stays as it is.");
  expect(say("apply.there.line", { count: 2 })).toBe("They stay as they are.");
});

test("a value is put in as it is", () => {
  expect(putIn("{a} and {b}", { a: "{b} $& $1", b: 2 })).toBe("{b} $& $1 and 2");
});

test("the words around a value that is drawn in its own way come in two parts", () => {
  expect(sayAround("instances.found-worlds", "world", { count: 2 })).toEqual(["World: ", " and 2 more"]);
  expect(sayAround("instances.found-world", "world")).toEqual(["World: ", ""]);
});

test("a value that is missing, and one that has no place, are reported", () => {
  const report = vi.fn<(error: Error) => void>();
  vi.stubGlobal("reportError", report);

  expect(putIn("{a} and {b}", { b: 2 })).toBe("{a} and 2");
  expect(putIn("none", { c: 1 })).toBe("none");
  expect(putIn("{a-b}", {})).toBe("{a-b}");

  expect(report.mock.calls.map(([error]) => error.message)).toEqual([
    "a does not fit the text: {a} and {b}",
    "c does not fit the text: none",
    "a-b does not fit the text: {a-b}",
  ]);
});

// The compiler sees to the other half: a key that is not in the file does not compile.
test("the file has no text that nothing uses", () => {
  expect(code.length).toBeGreaterThan(10);
  const unused = Object.keys(english).filter(
    (key) => !code.some(([, text]) => text.includes(`"${key}"`)),
  );

  expect(unused).toEqual([]);
  // With a dot in it, a key looks like no class, command or id that the code names as well.
  expect(Object.keys(english).filter((key) => !key.includes("."))).toEqual([]);
});
