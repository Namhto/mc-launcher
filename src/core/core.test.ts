import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type CoreEvent } from "./bindings";
import { onCoreEvent } from "./events";
import { reportProblems } from "./problems";

const cleanups: (() => void)[] = [];
afterEach(async () => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  // The listener is taken away a moment later, and still needs the core for that.
  await new Promise((resolve) => setTimeout(resolve));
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
  const { ready, stop } = onCoreEvent("log", (line) => lines.push(`${line.level}: ${line.text}`));
  await ready;

  await send({ type: "log", data: { level: "info", text: "one" } });
  await send({ type: "tasksGone", data: [1] });
  await send({ type: "log", data: { level: "error", text: "two" } });
  stop();
  await send({ type: "log", data: { level: "info", text: "three" } });

  expect(lines).toEqual(["info: one", "error: two"]);
});

test("a subscriber that stops leaves no listener, even when it stops at once", async () => {
  const calls: unknown[] = [];
  mockIPC((command, args) => {
    calls.push(command === "plugin:event|unlisten" ? [command, args] : command);
    return 5;
  });

  onCoreEvent("log", vi.fn()).stop();

  await vi.waitFor(() =>
    expect(calls).toEqual([
      "plugin:event|listen",
      ["plugin:event|unlisten", { event: "core-event", eventId: 5 }],
    ]),
  );
});

test("all subscribers share one listener, which goes with the last of them", async () => {
  const calls: string[] = [];
  mockIPC((command) => {
    calls.push(command);
    return 5;
  });

  const [first, second] = [onCoreEvent("log", vi.fn()), onCoreEvent("tasksGone", vi.fn())];
  await Promise.all([first.ready, second.ready]);
  first.stop();
  first.stop();
  const third = onCoreEvent("log", vi.fn());
  await third.ready;
  second.stop();
  expect(calls).toEqual(["plugin:event|listen"]);

  third.stop();
  await vi.waitFor(() => expect(calls).toEqual(["plugin:event|listen", "plugin:event|unlisten"]));
});

test("a subscriber that stopped before it was ready gets nothing", async () => {
  mockCore();
  const handler = vi.fn();

  onCoreEvent("log", handler).stop();
  await send({ type: "log", data: { level: "info", text: "one" } });

  expect(handler).not.toHaveBeenCalled();
});

test("a subscriber is ready only when the core knows of it", async () => {
  let answer: (id: number) => void = () => undefined;
  mockIPC(() => new Promise<number>((resolve) => (answer = resolve)));
  const isReady = vi.fn();

  const { ready, stop } = onCoreEvent("log", vi.fn());
  cleanups.push(stop);
  void ready.then(isReady);
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(isReady).not.toHaveBeenCalled();

  answer(5);
  await vi.waitFor(() => expect(isReady).toHaveBeenCalled());
});

test("an error in a subscriber is reported and the next subscriber still gets the event", async () => {
  mockCore();
  const onError = vi.fn((event: ErrorEvent) => event.preventDefault());
  window.addEventListener("error", onError);
  cleanups.push(() => window.removeEventListener("error", onError));
  const error = new Error("a broken screen");
  const next = vi.fn();
  const first = onCoreEvent("log", () => {
    throw error;
  });
  const second = onCoreEvent("log", next);
  cleanups.push(first.stop, second.stop);
  await Promise.all([first.ready, second.ready]);

  await send({ type: "log", data: { level: "info", text: "one" } });

  expect(onError.mock.lastCall?.[0].error).toBe(error);
  expect(next).toHaveBeenCalledTimes(1);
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
  const coreError = { code: "invalidInput", message: "No." };
  const thrownAnswer = Object.assign(new Event("unhandledrejection"), { reason: coreError });
  const circular: Record<string, unknown> = {};
  circular.self = circular;

  window.dispatchEvent(new ErrorEvent("error", { error, message: "broken" }));
  window.dispatchEvent(new ErrorEvent("error", { message: "only a message" }));
  window.dispatchEvent(rejection);
  window.dispatchEvent(thrownAnswer);
  window.dispatchEvent(new ErrorEvent("error", { error: circular }));
  window.dispatchEvent(Object.assign(new Event("unhandledrejection"), { reason: undefined }));

  expect(reported).toEqual([
    ["report_problem", { text: error.stack }],
    ["report_problem", { text: "only a message" }],
    ["report_problem", { text: "refused" }],
    ["report_problem", { text: JSON.stringify(coreError) }],
    ["report_problem", { text: "[object Object]" }],
    ["report_problem", { text: "undefined" }],
  ]);
});

test("a report that fails is not reported again", async () => {
  const answer = vi.fn(() => refuse("the core is gone"));
  mockCore(answer);
  cleanups.push(reportProblems());

  window.dispatchEvent(new ErrorEvent("error", { message: "broken" }));
  await new Promise((resolve) => setTimeout(resolve, 20));

  // Vitest also fails the run when the failed report itself is left unhandled.
  expect(answer).toHaveBeenCalledTimes(1);
});
