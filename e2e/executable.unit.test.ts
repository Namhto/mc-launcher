// @vitest-environment node
import path from "node:path";
import { afterEach, expect, test, vi } from "vitest";
import { chooseExecutable } from "./executable";

const thisFile = import.meta.filename;
afterEach(() => void vi.restoreAllMocks());
const noBuild = () => {
  throw new Error("nothing should be built");
};

test("a given executable is used, and nothing is built", () => {
  expect(chooseExecutable(thisFile, noBuild)).toBe(thisFile);
});

test("a relative path starts at the repository", () => {
  vi.spyOn(process, "cwd").mockReturnValue(path.parse(thisFile).root);

  expect(chooseExecutable("e2e/executable.unit.test.ts", noBuild)).toBe(thisFile);
});

test("without one, the test build is used", () => {
  expect(chooseExecutable(undefined, () => thisFile)).toBe(thisFile);
  expect(chooseExecutable("", () => thisFile)).toBe(thisFile);
});

test("a missing file is named, whether it was given or built", () => {
  const missing = path.join(import.meta.dirname, "missing.exe");

  expect(() => chooseExecutable(missing, noBuild)).toThrow(`no executable at ${missing}`);
  expect(() => chooseExecutable(undefined, () => missing)).toThrow(missing);
});
