import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type CoreEvent } from "./bindings";
import { onCoreEvent } from "./events";
import { reportProblems } from "./problems";

const cleanups: (() => void)[] = [];
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  clearMocks();
});

/** Stands in for the core: what a command answers, or throws. */
function mockCore(answer: (command: string, args: unknown) => unknown = () => null) {
  mockIPC(answer, { shouldMockEvents: true });
}

/** Fails a command the way Tauri does: with the plain answer, not with an `Error`. */
function refuse(answer: unknown): never {
  throw answer;
}

const send = (event: CoreEvent) => emit("core-event", event);

test("a command gives its typed result", async () => {
  mockCore((command) => command === "app_info" && { name: "MC Launcher", version: "1.2.3" });

  const info = await commands.appInfo();

  expect(info.version).toBe("1.2.3");
});

test("an error of the core is a value with a code and a sentence", async () => {
  const error = { code: "invalidInput", message: "There is nothing to report." };
  mockCore(() => refuse(error));

  expect(await commands.reportProblem("")).toEqual({ status: "error", error });
});

test("a failure that does not come from the core is thrown", async () => {
  mockCore(() => refuse("Command report_problem not found"));

  await expect(commands.reportProblem("x")).rejects.toThrow("Command report_problem not found");
});

test("a subscriber gets the events of its type until it stops", async () => {
  mockCore();
  const lines: string[] = [];
  const stop = onCoreEvent("log", (line) => lines.push(`${line.level}: ${line.text}`));

  await send({ type: "log", data: { level: "info", text: "one" } });
  await send({ type: "state", data: { task: 1, state: { type: "running" } } });
  await send({ type: "log", data: { level: "error", text: "two" } });
  stop();
  await send({ type: "log", data: { level: "info", text: "three" } });

  expect(lines).toEqual(["info: one", "error: two"]);
});

test("a subscriber that stops at once gets nothing and leaves no listener", async () => {
  mockCore();
  const handler = vi.fn();

  onCoreEvent("log", handler)();
  await send({ type: "log", data: { level: "info", text: "one" } });

  expect(handler).not.toHaveBeenCalled();
});

test("script errors and rejected promises are reported to the core", () => {
  const reported: unknown[] = [];
  mockCore((command, args) => {
    reported.push([command, args]);
    return null;
  });
  cleanups.push(reportProblems());
  const error = new Error("broken");
  const rejection = Object.assign(new Event("unhandledrejection"), { reason: "refused" });

  window.dispatchEvent(new ErrorEvent("error", { error, message: "broken" }));
  window.dispatchEvent(new ErrorEvent("error", { message: "only a message" }));
  window.dispatchEvent(rejection);

  expect(reported).toEqual([
    ["report_problem", { text: error.stack }],
    ["report_problem", { text: "only a message" }],
    ["report_problem", { text: "refused" }],
  ]);
});

test("a report that fails is not reported again", async () => {
  const answer = vi.fn(() => refuse("the core is gone"));
  mockCore(answer);
  cleanups.push(reportProblems());

  window.dispatchEvent(new ErrorEvent("error", { message: "broken" }));
  await new Promise((resolve) => setTimeout(resolve, 20));

  expect(answer).toHaveBeenCalledTimes(1);
});
